# Project Depot Physics: the player's weight sharing (`D-*`) and the AI (`DA-*`)

Project Depot Physics runs every shared rule of [common-model.md](common-model.md) for the player's
road vehicle, with the overrides listed here. It holds only changes that **override** a behaviour of
OMSI 2; behaviour that only adds to OMSI 2 stays on in both engines. There are twelve overrides: `D-1`
(the plan's decision D2), `D-2`, `D-3`, `D-4`, `D-5` to `D-7` for steerable axles, `D-8` for the
tyres' forces from their slip (along and across the road), `D-9` for the damper of a
pusher's joint, `D-10` for the axles' own mass on tyre springs and the suspension types, and
`D-11` for the roll of a beam axle (every axle; its entries or its type's defaults), and `D-12`
for rolling over. The AI road vehicle
is today's Depot AI, `DA-1` to `DA-6`.

How to read an entry (inputs, outputs, module, basis, status) is explained in the [README](README.md).
Module paths are under `crates/omsi-sim/src/`. Every rule that differs between the engines is chosen
in one place, `physics/implementation/engine.rs` (one method of `Engine` per rule); the Depot rules
themselves are in `physics/implementation/depot/`.

## Index

| Id | Concept | Basis |
|---|---|---|
| `C-1` to `C-12` | everything in [common-model.md](common-model.md), as it is there | see each entry |
| [D-1](#d-1-static-load-share-about-cog) | the weight is shared about `[cog]` | physics |
| [D-2](#d-2-the-people-aboard-move-cog-and-add-to-the-inertia) | the people aboard move `[cog]` and add to the inertia | physics |
| [D-3](#d-3-the-tyres-hold-axle-by-axle-with-the-turning-they-must-start) | the tyres hold axle by axle, with the turning they must start | physics, tuned |
| [D-4](#d-4-the-payload-slows-the-body-damping) | the payload slows the body's damping | physics |
| [D-5](#d-5-steerable-axles-and-the-turning-line) | steerable axles and the turning line | physics |
| [D-6](#d-6-modes-of-a-steerable-axle) | modes of a steerable axle | physics |
| [D-7](#d-7-scrub) | scrub of tyres that do not point at the centre of the turn | physics, tuned |
| [D-8](#d-8-tyre-forces-from-slip-dugoff) | tyre forces from slip (Dugoff), along and across the road | physics, tuned |
| [D-9](#d-9-the-joint-damper-of-a-pusher) | the joint damper of a pusher, hardening against jackknifing | physics, tuned |
| [D-10](#d-10-unsprung-axles-tyre-springs-and-suspension-types) | the axles' own mass on tyre springs, and the suspension types (air, leaf, coil, mixed) | physics, estimated |
| [D-11](#d-11-beam-axle-roll) | the roll of a beam axle: spring track, anti-roll bar, roll centre, rebound damping (every axle; entries or type defaults) | physics, estimated |
| [D-12](#d-12-rolling-over) | rolling over: no roll damping with a side in the air, a tipped body lies on its side | physics, tuned |
| [DA-1](#da-1-path-follower) | path follower | tuned |
| [DA-2](#da-2-pure-pursuit) | pure pursuit steering | tuned |
| [DA-3](#da-3-heading) | heading | physics |
| [DA-4](#da-4-ground-plane) | ground plane | tuned |
| [DA-5](#da-5-sprung-body) | sprung body | tuned |
| [DA-6](#da-6-static-pose) | static pose | physics |

The Depot engine and the Depot AI are two separate choices (D6 of the plan): a vehicle's engine is
chosen when it appears and never changes, the `[depot_physics]` key applies to the player's vehicle
only, and AI copies follow the launcher's setting.

## D-1. Static load share about `[cog]`

- **Inputs**: `[mass]`, `[cog]` (`cog_y`), `achse_long` (`y_i`), `achse_feder` (`k_i`),
  `achse_maxforce` (`F_max,i`). **Outputs**: the rest compression of every strut and the body's rest
  height and pitch. **Module**: `physics/implementation/suspension.rs` (the load reference of `C-3`
  adds nothing), `physics/implementation/spec.rs` (`kinematic_wheel_rest_loads`, the centre `cog_y`).
- **Basis**: *physics*: the weight acts at the centre of gravity, so the struts must balance it
  there. **Status**: the equations are checked by the conformance tests of phase 7; no claim is made
  here about OMSI 2 (the rule it replaces, `K-1`, is the one Classic keeps).

The weight is shared about the centre of gravity: with `W = m g`,

```
Σ F_i                 = W
Σ F_i · (y_i - cog_y) = 0
```

With springs the compression is `s_i = z - θ · y_i` (nose down positive). Let `S0 = Σ k_i`,
`S1 = Σ k_i · y_i`, `S2 = Σ k_i · y_i²` and `M = W · cog_y` (the moment of the weight about the
origin). Then:

```
z = (W · S2 - S1 · M) / (S0 · S2 - S1²)
θ = (S1 · W - S0 · M) / (S0 · S2 - S1²)
s_i = z - θ · y_i
```

For `cog_y = 0` this is the Classic share, `K-1`. A centre of gravity ahead of the middle presses the
front springs more (the nose stands lower); behind it, the rear. The rule is valid while every spring
is pressed and below `F_max,i`. For three or more axles `rest_loads` is the least-squares linear
share, used to place the vehicle at rest, with a floor of 0.2 of an even split on a wheel's load.

**What it means for a mod.** A fuel tank or the engine's place moves the centre of gravity without
changing the axles. Under Depot the axle loads follow it. A mod whose springs were sized for the
origin rule stands differently here: this is the one visible difference between the engines on a
vehicle at rest.

**With `D-10`.** These empty rest loads, less each axle side's own weight, are also the nominal
load `P0` an air-sprung side carries at its design travel.

## D-2. The people aboard move `[cog]` and add to the inertia

- **Inputs**: `[mass]`, `[cog]` (`cog_x`, `cog_y`), `[schwerpunkt]` (`cog_z`), `[momentofintertia]`
  (`I_0`), and for each section the people in it: each one's `.hum` `[mass]` (`m_j`) and the centre
  of their own body in the section's frame (`r_j`; see "Each person's centre of mass" below).
  **Outputs**: the body's centre of gravity, so the load on every axle and every side follows it
  through `D-1` and the struts of `C-3` and the bend's pull rolls it by its height (`C-7`), and the
  body's inertia (`C-8`). **Module**: `physics/implementation/depot/load_share.rs` (`loaded_body`),
  `physics/implementation/body.rs` (`set_payload`), `people/aboard.rs` (`payload_by_section`),
  `people/rig/com.rs` (`BodyCom`).
- **Basis**: *physics*: the people and the bus make one rigid body; their weight acts where they are.
  **Status**: the equations are checked by unit tests; no claim is made here about OMSI 2. Classic
  keeps today's rule: the people add their mass at `[cog]`, wherever they are, and the inertia stays
  the file's.

With `M` the body's own mass, `c_0 = (cog_x, cog_y, cog_z)` and `P = Σ m_j` the people's mass:

```
c'  = (M · c_0 + Σ m_j · r_j) / (M + P)
I'  = I_0 + A(M · (c_0 - c')²) + A(Σ m_j · (r_j - c')²)
A(v) = (v_y + v_z,  v_x + v_z,  v_x + v_y)        about the pitch, roll and yaw axes
```

(`v²` taken along each axis.) The products of inertia are left out: the body's inertia is diagonal
(`C-8`). The model origin stays where it is when the centre moves, and so does the motion of every
point of the body; the new inertia applies from the next step. Each section of an articulated bus
takes the people in it, in its own frame. With nobody aboard the centre is `[cog]` and the inertia
`[momentofintertia]`, exactly.

**Each person's centre of mass.** Worked out once for each human type when it is loaded, from the
joints of its rig in two still postures, with the segment shares of the anthropometric tables (D. A.
Winter, *Biomechanics and Motor Control of Human Movement*, table 4.1: head 8.1 %, trunk 49.7 %, each
thigh 10 %, shank 4.65 %, foot 1.45 %, upper arm 2.8 %, forearm 1.6 %, hand 0.6 %). Standing upright
with the arms down, it lies over the feet at about 0.57 of the body's height (1.02 m for a 1.77 m
man); seated upright with the thighs level and the hands on the lap, about 0.07 m ahead of the hips
and 0.19 m over them. A person's centre is that point from their place in the cabin, turned the way
they face. A rig made from broken `[links]` gives the centre of the body as broken as it is drawn.

**What the player notices.** A crowd at the front presses the front axle more and the bus stands a
little nose down; people bunched on one side lean it to that side; a full rear raises the nose and
moves grip to the driven rear axle. A full bus leans and pitches a little more under the brakes and
in bends (its centre of gravity higher) and, once its tyres slide, turns and stops turning more
slowly (its inertia larger). The AI's buses are not affected (`DA-*`).

## The Depot AI

An AI road vehicle on its route is a sprung body (`AiBody`) that follows the planner's path. Its
pieces are `DA-1` to `DA-6`. Module for all: `ai/road.rs`. Traffic planning and the target speed are
shared with the Classic AI. When a vehicle is hit by the player it becomes the player's rigid body, as
in `KA-6` of [classic-model.md](classic-model.md) (decision D3 of the plan), under the Depot rules of
`D-1`.

Notation: `wb` is the wheelbase, `v` the speed, `ψ` the heading, `δ` the steering angle.

## DA-1. Path follower

- **Inputs**: the planner's position and speed `v_plan`, the vehicle's position along the path
  (`along` is the signed distance the vehicle is behind its planned point). **Outputs**: the speed
  `v`. **Module**: `ai/road.rs`.
- **Basis**: *tuned*.

The rotation point is led by the planner's position, and the speed catches up with it:

```
v = clamp( v_plan + 1.5 · along , 0 , v_plan + 3 )
v = 0   when  v_plan < 0.02  and  |along| < 0.05
```

## DA-2. Pure pursuit

- **Inputs**: the path ahead, `v`, `wb`, the model's steering lock, the path's curvature `κ_bend`.
  **Outputs**: the steering angle `δ`. **Module**: `ai/road.rs`. **Basis**: *tuned*.

```
L      = max(1.2 · wb, 3.5) + 0.6 · min(v, 20)               look-ahead distance
δ_want = atan(2 · wb · sin α / reach)                        α: angle to the look-ahead point
lock   = max(lock_model, min(1.15 · atan(κ_bend · wb), 60°)) unless the model's lock is forced
limit  = atan(20 · wb / v²)                                  lateral-acceleration limit
```

The steering angle moves toward `clamp(δ_want, −lock, lock)` and the limit at 25°/s for a vehicle over
6000 kg, 40°/s otherwise (1.5 times as fast while above the model's lock), smoothed with the time
constant 0.08 s (`dt / 0.08` per frame). The lock beyond the model's keeps the vehicle on a junction's
path (#249).

## DA-3. Heading

- **Inputs**: `v`, `δ`, `wb`. **Outputs**: the heading and the rotation point's position.
  **Module**: `ai/road.rs`. **Basis**: *physics* (the kinematic bicycle model).

```
dψ = v · dt · tan δ / wb
```

The rotation point is integrated at the midpoint of the heading step.

## DA-4. Ground plane

- **Inputs**: the road surface under each wheel. **Outputs**: the plane `h = a + b · long + c · lat`.
  **Module**: `ai/road.rs`. **Basis**: *tuned*.

The plane is the least-squares fit through the wheels' contact heights, each wheel read on its own
face of the ground (a ray from 3 m above, with the 0.3 m drop rule).

## DA-5. Sprung body

- **Inputs**: the plane of `DA-4`, the acceleration along and across, `m`, `h_cog`
  (`[schwerpunkt]`), the axles' `achse_feder` and `achse_daempfer`. **Outputs**: heave, pitch and roll
  about the plane, and the `Axle_Suspension` the scripts read. **Module**: `ai/road.rs`.
  **Basis**: *tuned*.

Heave, pitch and roll are three spring-damper systems, run in 4 substeps per frame. Pitch is driven by
`m · a_long · h_cog` and roll by `−m · a_lat · h_cog`. They are clamped to ±0.15 m, ±0.07 rad and
±0.09 rad.

- The spring and damper of each mode come from the wheels' springs and dampers. A file without springs
  gets 1.5 Hz at 0.35 of the critical damping.
- The damping is raised to at least 0.8 of the critical damping.
- The inertia is raised so that no mode passes about 6 Hz (38 rad/s), which keeps the 4 substeps stable.

## DA-6. Static pose

- **Inputs**: `[ai_deltaheight]`, the axle loads of `D-1`, `achse_feder`. **Outputs**: the vehicle's
  height at rest and its static `Axle_Suspension`. **Module**: `ai/road.rs`. **Basis**: *physics*.

The pose at rest is the `[ai_deltaheight]` offset plus the sag of each wheel, `min(F_i / k_sag, 0.24)`
m, with `F_i` the load of the weight shared about `[cog]` (`D-1`).

**With `D-10`.** The payload adds to the sprung body only: the axles' masses never change.

## D-3. The tyres hold axle by axle, with the turning they must start

- **Inputs**: each tyre's grip (`μ · N_i`, its load from its strut as in `C-7`) and lever `y_i` (m
  forward of the centre of gravity), the bend's pull `F = m · v² · κ` less a joint's push (as in
  `C-7`), the body's yaw inertia `I_z` (`C-8`, with `D-2`) and its yaw rate. **Outputs**: whether the
  tyres still hold (`C-7`'s holding state). **Module**: `physics/implementation/depot/grip.rs`
  (`holds_across`, `yaw_accel`), `physics/implementation/tyre.rs` (`lateral_start`).
- **Basis**: *physics* for the split of the force between the axles; *physics* for the tyres'
  relaxation length (`TYRE_RELAXATION`, 0.5 m, the same as `D-8`'s). **Status**: checked by unit tests; no claim is made
  here about OMSI 2. Classic keeps `C-7`: the bend's pull against the grip of all tyres together,
  with no turning to start. This rule applies in full under 1 m/s and fades out by 3 m/s (the
  handover band of `D-8`); above, the tyres' slip angles carry the bend.

While holding, the body's yaw rate is set to `v · κ` (`C-7`), so the tyres must also give the moment
that starts or stops that turning. With the tyres ahead of the centre of gravity at their
grip-weighted lever `y_f` and those behind at `y_r`:

```
F_f + F_r         = F
y_f F_f + y_r F_r = - I_z · ω̇
|F_f| ≤ μ N_f  and  |F_r| ≤ μ N_r        the tyres hold
```

`ω̇` is the change of the yaw rate over a substep, followed with the lag of the tyres' relaxation,
`τ = 0.6 m / max(v, 1 m/s)`: a steering key that sets the full bend in one step does not ask an
endless force. A body with tyres on one side of its centre of gravity only (a rear section on one
axle) is held by all of them together, as in `C-7`.

**What it means.** In a steady bend nothing changes: the weight is shared about `[cog]` (`D-1`), so
`N_f · y_f = - N_r · y_r` and each axle is asked the same share of its grip as all the tyres
together. A quick swing of the steering (a lane change, a swerve) now asks more of the tyres, the
more so the larger `[momentofintertia]`'s yaw value (and the passengers' share, `D-2`): on the test
bus at 50 km/h, a swing to and back from the steering's position in one second lets the tyres go at
0.24 of the lock with a yaw inertia of 130 t m² (Classic: 0.34), 0.14 with 400 t m². Braking or
accelerating in a bend moves load between the axles and lets the lighter one go first. A
`[momentofintertia]` far larger than the bus's real one (about `m · (L² + W²) / 12`) now shows as a
bus that lets go too easily in quick manoeuvres; the value belongs fixed in the file (Principle III).

## D-4. The payload slows the body damping

- **Inputs**: `f_body` of the empty body (`C-8`), `[mass]`, the people aboard. **Outputs**: `f_body`
  with the payload. **Module**: `physics/implementation/depot/load_share.rs` (`loaded_body_freq`),
  through `set_payload`.
- **Basis**: *physics*. **Status**: checked by unit tests; no claim is made here about OMSI 2.
  Classic keeps the empty body's (`K-5`).

The springs stay and the mass grows, so the body's pitch and roll follow the heavier body:

```
f_body = f_body,empty · sqrt( m_empty / (m_empty + payload) )
```

## D-5. Steerable axles and the turning line

> In the game for every section, leading or behind a joint, with the modes the scripts pick
> (spec 004, phases 3 to 5).

- **Inputs**: `achse_steer_angle` (`lock_i`, the axle's own lock) and `achse_steer_centring` of each
  steerable axle (`docs/FORMATS.md`), `achse_long` (`y_i`), each axle's load at rest `F_i` (`D-1`),
  each steerable axle's angle `δ_i` (`D-6`), `[inv_min_turnradius]`, `[rot_pnt_long]` (`C-6`). **Outputs**: the section's turning line `y_turn`, the full-lock curvature `κ_max` and the
  driver's curvature `κ`. **Module**: `physics/implementation/depot/steering.rs` (`turning_line`,
  `full_lock`), chosen in `physics/implementation/engine.rs`; the values in
  `physics/domain/spec.rs` (`SteerAxle`).
- **Basis**: *physics*: the body turns about the point where the side forces of its tyres
  balance, each axle's in proportion to its load (cornering stiffness in proportion to load) and to
  its slip; one rigid axle turns about its own line, several about their load-weighted middle.
  **Status**: checked by the conformance tests; no claim is made here about OMSI 2, which has no
  steerable axle of its own (the scripts only animate one). Classic, and a section with no steerable
  axle under Depot, keep `C-6` and `C-9` exactly.

An axle is steerable when its `[newachse]` carries both parameters; in a section with at least one,
every other axle is rigid, except the leading section's front axle, which the driver steers. Per
section and per substep:

```
p_i     = y_i − tan(δ_i) / κ            where axle i points on the body's middle (y_i for a rigid one)
y_turn  = Σ F_i · p_i / Σ F_i           over the section's axles but the leading front axle,
                                        F_i the axle's load at rest (D-1); then kept between the
                                        rearmost axle and 0.5 m behind the front one
y_turn  = the C-6 line                  when every axle but the front one steers
```

`κ` and `δ_i` are the substep before's (`D-6`); `|κ|` is taken as at least `10⁻³` 1/m, as straight
on a steered axle points at no finite place (and the line then hardly matters). An axle that points
at the centre of the turn about the line (`p_i = y_turn`) does not move it; one that turns less than
that pulls the line its way, so that the rear axles' tyres share the slip and none fights the others
alone.

The front wheels keep the lock `C-6` gives them, from the file's `[rot_pnt_long]` line (`y_rot`);
the full lock follows the current line:

```
lock_front = atan( [inv_min_turnradius] · |y_front − y_rot| )
κ_max      = tan(lock_front) / |y_front − y_turn|
κ          = s · κ_max                  s ∈ [−1, 1] the driver's steering
```

The tyres of each axle still point at the centre of the turn (Ackermann, `C-6`) about their axle's
angle. A section behind a joint takes its curvature from the joint (`C-9`), with its own axles,
loads and line.

**Closed forms** (the conformance vehicles of `crates/omsi-sim/tests/support/vehicles.rs`, every
`[inv_min_turnradius]` 0.12 1/m):

- **V2**, 6x2 rigid, axles at `4.4`, `−1.9`, `−5.2` m, `[cog]` y `0.4`, `y_rot = −1.9`; the loads at
  rest share `0.478 : 0.306 : 0.216`, and `lock_front = atan(0.12 · 6.3) = 37.09°`. Tag axle pointing
  at the centre of a turn about the middle axle: `y_turn = −1.9`, `κ_max = 0.120` 1/m, radius 8.33 m
  at the line. Tag axle at a 15° lock, which that full lock would ask 18.2° of: `y_turn = −2.285`,
  `κ_max = 0.1131` 1/m, radius 8.84 m (solved together, the line and the full lock). Tag axle locked:
  `y_turn = (0.306 · −1.9 + 0.216 · −5.2) / 0.522 = −3.265`, `κ_max = 0.0986` 1/m, radius 10.14 m.
  Locking the tag axle widens the full-lock circle by 1.3 m (1.8 m from one that points at the
  centre).
- **V5**, articulated 8x2: the rear section has axles at `1.2` and `−4.2` m, `[cog]` y `0.6`, its
  ball at `5.6`; the front section's line is at `−2.5`, its ball at `−4.4`, `1.9` m behind it
  (`D = −1.9` m, counted forward). The joint carries part of the rear section, and its axles' loads
  at rest share `0.571 : 0.429`. Fourth axle steerable by `34.85°`, which points it at the centre
  of the turn at half steering: `y_turn = 1.2`, `d = 4.4` m, the axle at `−s_f · lock` with
  `s_f = 0.70`; locked: `y_turn = 0.571 · 1.2 + 0.429 · −4.2 = −1.12`, `d = 6.72` m. At half
  steering (`R = 16.67` m) the steady articulation angle of `C-9`, `R · sin α + D · cos α = d`, is
  21.7° steering and 30.1° locked, and the rear section's line runs on a circle of 16.19 m and 15.37 m:
  the rear section cuts the corner less with its last axle steering. Without the declaration it
  turns about its file's line, here `1.2`, as `C-9` has it.

## D-6. Modes of a steerable axle

> As `D-5`: in the game for every section.

- **Inputs**: the axle's mode `Axle_Steer_Mode_<n>` and angle `Axle_Steer_Angle_<n>` from the
  scripts (`docs/FORMATS.md`), `lock_i` and the centring rate `c_i` (`achse_steer_centring`, °/s),
  the driver's steering `s` (`D-5`) or, behind a joint, the joint's curvature `κ_joint` (`C-9`), the
  turning line `y_turn` (`D-5`). **Outputs**: the axle's angle `δ_i` (the scripts'
  `Axle_Steering_<n>_L/R`), the locked flag `Axle_Steer_Locked_<n>`.
  **Module**: `physics/implementation/depot/steering.rs` (`target_angle`, `advance`), the state in
  `physics/domain/steering.rs` (`SteerState`).
- **Basis**: *physics*: the proportional law is how the steered tag axle of a 6x2-4 is linked to
  the steering; an actuator moves at a finite speed. **Status**: checked by unit tests; no claim is
  made here about OMSI 2.

The game never locks a steerable axle by itself: speed, gear, fault or dashboard logic is the
vehicle's script's, through the mode (0 for a script that does not know the variable).

```
mode 0 (basic)   target = σ_i · s · lock_i       σ_i = −1 if y_i < y_turn  (behind the line: the other way, a tag axle)
                                                 σ_i = +1 if y_i > y_turn  (ahead of it: the same way, a twin-steer axle)
                                                 σ_i =  0 on the line
                 s   = κ / κ_max                 the leading section
                 s_f = clamp( κ_joint / κ_max, −1, 1 )      a section behind a joint, κ_max of the leading section
mode 1 (locked)  target = 0
mode 2 (script)  target = clamp( Axle_Steer_Angle_<n>, −lock_i, lock_i )
any other mode   mode 0, one log line per vehicle; a script angle that is not a number: mode 0

δ_i  → target, at most  c_i  degrees per second, in every mode
Axle_Steer_Locked_<n> = 1  while mode 1 has brought δ_i to 0, else 0
```

`σ_i` and `s` use the turning line and the full lock of the substep before (1/240 s of lag), which
breaks the loop between the line and the angles. Behind a joint the axle follows the joint's bend
rather than the steering wheel, so it steers as the section enters the bend, not before. In a mode
change the angle moves at the centring rate, and the line (`D-5`), which follows the angle, and the
full lock move without a jump, and so does the body. The rate limits the angle while following the
steering too: a steering wheel turned faster than `c_i` (with a mouse, for example) makes the axle
lag, so a mod sets `achse_steer_centring` high enough to keep up. A rigid axle of a section with
steerable axles shows `Axle_Steering_<n>` = 0.

**What it means for a mod.** A 6x2-4 with a steered tag axle needs only the two parameters: in
mode 0 the tag axle turns against the front wheels. Locking it above a speed, in reverse or on a
fault is a line of the bus's script (`Axle_Steer_Mode_<n>` = 1), and the tag axle centres smoothly at
its centring rate; a dashboard lamp can read `Axle_Steer_Locked_<n>`. Mode 2 lets a script compute
any other law (pointing at the centre of the turn, a speed-dependent ratio) and hand the angle over.

## D-7. Scrub

> As `D-5`: in the game for every section.

- **Inputs**: each tyre's angle and the angle that points it at the centre of the turn (`C-6`), the
  road's reach `μ · grip_i · h` (`C-7`). **Outputs**: how much of the road's grip each tyre takes
  across while the tyres hold, and its force across, which enters `D-3`. **Module**:
  `physics/implementation/depot/steering.rs` (`scrub_reach`), `physics/implementation/tyre.rs`
  (`lateral_start`), the angle `SCRUB_FULL_ANGLE` in `physics/domain/params.rs`.
- **Basis**: *physics* for the friction; *tuned* for the angle. **Status**: checked by the
  conformance tests; no claim is made here about OMSI 2. This rule applies in full under 1 m/s and
  fades out by 3 m/s; above, the tyre's slip angle gives the scrub (`D-8`).

Under `C-7` the leading section's tyres hold with unlimited reach, which is right only while every
tyre points at the centre of the turn. In a section with steerable axles, while the tyres hold, only
the front axle's tyres keep the unlimited reach; every other tyre is held with a share of the road's
reach that grows with how far it points off the centre of the turn, `δ_off`:

```
reach_i = min( |δ_off,i| / SCRUB_FULL_ANGLE , 1 ) · μ · grip_i · h        SCRUB_FULL_ANGLE = 5°
```

as a tyre's side force grows with its slip angle up to the road's grip. The 5° is tuned on V2
with its tag axle steering: no angle from 1° to 12° kicks the body as the steering passes
through it; at 3° and below a tag axle pulling away in a turn costs more drive than a rigid one;
at 5° it does not, and with the tag axle locked the bus needs 3.5 times the drive at full lock
(SC-006). A tyre that points at the centre takes nothing across and slides nowhere; one far off it scrubs with the road's whole grip. A
section with steerable axles behind a joint is held at each tyre rather than at its turning line
(`C-9`), so its rigid axles scrub as well, and its driver's axle is none: every tyre's reach follows
the rule above. These forces across enter `D-3`'s balance with the others.

While holding, the section is also held at its turning line (`D-5`): no speed across at the point
of the line in the body's middle, with unlimited reach, as `C-9` holds a section behind a joint.
Behind a joint that hold takes at most the road's reach of all the section's tyres, `Σ μ · grip_i ·
h`, which is what `C-9` lets it take at its line, and the section holds again (`C-7`) only once the
speed across at its line is under 0.1 m/s as well, since every tyre of it may scrub.
Without it the scrubbing tyres alone would set where the body turns: with a locked tag axle, about
the lighter axle instead of the load-weighted middle. A scrubbing tyre slides across by design, so it
is left out of the speed check by which the tyres hold again (`C-7`).

With steerable axles, while holding, the tyres take no roll across and the bend's pull rolls the
body whatever the body's speed along and across (`C-7` does so only while the body follows its
wheels: over 1 m/s along and under 0.5 m/s across at `[cog]`). Below 1 m/s the scrub rolled the body
away from the turn, and it rocked back as it reached that speed; with the turning line well behind
`[cog]`, as on a 6x2-4 whose line is on its driven axle, the speed across at `[cog]` passes 0.5 m/s in
a turn at town speeds, and the roll swapped between the tyres and the bend's pull in one step.

So a tandem's tyres slide across in a tight turn at walking speed, which costs drive and grip, and a
tag axle locked in a tight turn drags; a tag axle that turns less than the centre asks shares the
slip with the other rear axles (`D-5`) and costs about what a rigid tandem does.

**Why not the road's whole grip at any angle.** With Coulomb friction for every tyre off the centre
by more than a tolerance, a tag axle a fraction of a degree off it at a slight steer (a mouse's small
corrections) either fought the other axles with unlimited reach below the tolerance or dragged with
the whole grip above it: the bus needed far more drive to speed up, and crossing the tolerance gave
it a jolt. The share that grows with the angle has neither. With the turning line of the rigid axles
alone, a tag axle that turns less than the centre asks (as a linked one does) scrubbed alone against
the line's unlimited hold, with the road's whole grip at a few degrees: in a turn the bus needed far
more drive and spun its driven wheels. The line where the slip balances (`D-5`) shares it.

## D-8. Tyre forces from slip (Dugoff)

> In the game: the forces across the road (spec 007, phase 2) and along it, with the wheel's spin
> and its longitudinal slip (phase 3). Under the handover band `C-4` acts along the road as before.

- **Inputs**: each tyre's load `F_z` (its strut force, capped at `achse_maxforce`), its slip angle and
  longitudinal slip, the surface grip `μ` of `C-5`, the wheel's spin and `achse_inertia_inv`, the
  body's forward speed, the axle's `achse_maxwidth` and `achse_minwidth` (twin tyres) and whether the
  axle follows the steering wheel (steering compliance). **Outputs**: each tyre's force along and
  across, at its contact point; the wheel's spin; whether the body's tyres hold. **Module**:
  `physics/implementation/depot/tyre.rs` (the law), the Engine rules in
  `physics/implementation/engine.rs` (`slip_weight`, `tyre_step`, `tyre_across`, `tyre_trace`,
  `tyres_restart`) and `physics/implementation/tyre.rs` (`slip_forces`, the blend along in
  `prepare` and across in `lateral_start` and `lateral_end`);
  each wheel's `TyreState` in `physics/domain/vehicle.rs`. The physics log
  (`OMSI_DEBUG_PHYSICS`) shows each tyre's slip, slip angle and forces.
- **Basis**: *physics* for the Dugoff law, the tyre stiffness, the relaxation and the measured
  defaults; *tuned* for `v_c`, `k_μ`, `STEER_COMPLIANCE` and the handover band. **Status**: checked by
  unit tests against the closed-form law and by the scenarios of the test coach V6 in
  `tests/physics_model_depot.rs` (steady bends against the single track, ramp steer, double lane
  change, ice, reverse, the band, a braked bend with and without a test ABS, a straight stop, a
  light wheel under full brake, a lifted wheel leaving the other tyres to their own slip); its
  cost per frame of physics is in `.ai/specs/007-dugoff-tyres/timing.md`. Tried in the game by the
  maintainer (2026-12-04, a high-floor two-axle coach with script ABS and ASR, steering wheel): in a
  double lane change at 62 to 64 km/h the yaw lags the steering and the inner front wheel leaves
  the ground at 5.4 to 6.1 m/s² before any tyre slides (the physics log shows it; the wheel only
  hangs at its full spring travel, too little to see from the cab); a full brake in a 50 km/h
  bend runs wide without ABS and keeps the bend with the script's ABS; parked on a steep slope
  the bus neither creeps nor trembles; ordinary driving understeers slightly more, with no jolt
  moving off or stopping. In game the frame time is no higher than on `main` (`timing.md`). No claim is
  made here about OMSI 2. Classic keeps `C-4`, `C-5` and `C-7`.

Above walking pace the tyres no longer hold or let go together. Each tyre passes on the force its
own slip gives, along and across the road from one budget, by the model of Dugoff, Fancher and
Segel, with the slip angle lagged over the tyre's relaxation length.

**Slips.** With the tyre's velocity `v_x` along it and `v_y` across it at its contact point, and the
wheel's spin `ω` and radius `r`:

```text
κ      = (ω · r − v_x) / max(|v_x|, v_min)          longitudinal slip, clamped to [−1, 1]
α_kin  = atan( v_y / max(|v_x|, v_min) )            kinematic slip angle
α'    += (α_kin − α') · (1 − exp(−|v_x| · h / σ))   lagged slip angle, once per substep
```

`α'` starts from `α_kin` when the wheel lands and when the body speeds up past `HANDOVER_LOW`. The
exponential step is exact for a constant `α_kin`, so it stays stable at any speed and step.

**Stiffness.** Per tyre with load `F_t`, fitted through the two published points of a large tyre:

```text
F_c          = min(F_t, a / (2 b))                  a = 15.8 /rad, b = 1.74e-4 /(N · rad)
C_α(F_t)     = (a − b · F_c) · F_c                  grows less than the load, constant above 45.4 kN
n            = 2 if (achse_maxwidth − achse_minwidth) / 2 > TWIN_WIDTH, else 1
C_α,side     = n · C_α(F_z / n) · (STEER_COMPLIANCE on the front axle, else 1)
C_s          = c_s · F_z
```

`F_z` is the load of one axle side (one wheel of the body); a side wider than `TWIN_WIDTH` counts as
twin tyres that share it. The steering's compliance lowers the front axle's stiffness, the axle the
steering wheel turns (`C-6`); axles behind it, steerable by `D-5` or not, keep theirs.

**Force law.** With `μ_D` from the friction below:

```text
λ   = μ_D · F_z · (1 − |κ|) / (2 · sqrt(C_s² κ² + C_α,side² tan² α'))
f   = λ · (2 − λ) if λ < 1, else 1
F_x =   C_s · κ / (1 − |κ|) · f
F_y = − C_α,side · tan α' / (1 − |κ|) · f
```

**Friction.** The road's grip falls from its peak towards a sliding value as the tyre slides faster:

```text
v_s = |v_x| · sqrt(κ² + tan² α')
μ_D = k_μ · μ · (ρ + (1 − ρ) · exp(−v_s / v_c))
```

`μ` is the wheel's value of `C-5`. `k_μ = 1 / ρ`, so a tyre sliding fast passes `μ · F_z`, each
surface's limit as the table of `C-5` gives it; at its peak, at low sliding speed, the law passes at
most 4 % more (checked from 3 to 25 m/s). The wheel counts as slipping (`C-4`'s state, read by the
scripts and by `C-4`'s share in the band) while its tyre slides, as above, or the brake holds it
locked. (A tyre's force along leaves its linear part at `κ_sat = μ_D / (2 · c_s + μ_D)`, about 0.037
on a dry road, but passes only half its grip there: a wheel driven or braked firmly but within the
grip goes past it.)

**Wheel spin.** Over the band every wheel on the ground turns by the drive and the brake of `C-4`
(forces at the ground, as `C-4`'s slipping wheel turns) and its tyre's force along:

```text
I_inv = achse_inertia_inv (0.002 when absent)
ω    += Δv_x / r + h · I_inv · (F_drive − F_brake · sign(ω) − F_x(κ))
```

semi-implicit in `F_x` (its slope in `ω` taken at the start of the substep), so a light wheel stays
stable. `Δv_x / r` keeps a turning wheel with the road as the road's speed under it changes: the
torques turn only the slip, and the drive and the brakes pass on as under `C-4`, the wheels' own
inertia aside (with `0.002` a wheel weighs as a tonne of the bus when it speeds up). A wheel that
gripped under `C-4` starts the band rolling with the road. The brake never turns a wheel
backwards: a wheel it stops stays at `ω = 0` (locked) while the drive and the tyre's pull do not
beat it. The scripts read the spin as before (`Wheel_RotationSpeed_*`). Under the band the wheel
turns as `C-4` has it.

**Handover band.** Per body and substep, from its forward speed:

```text
w = clamp( (|v_fwd| − HANDOVER_LOW) / (HANDOVER_HIGH − HANDOVER_LOW), 0, 1 )
F = w · F_D-8 + (1 − w) · F_today
```

`F_today` is the force of `C-4`, `C-7`, `D-3` and `D-7` over the substep. At `w = 0` (under 1 m/s)
only those rules act, so a parked or standing bus behaves as before; at `w = 1` (over 3 m/s) they are
not evaluated. The holding state of `C-7` is kept only while `w < 1`; a body slowing back into the
band starts it as sliding and holds again by `C-7`'s rule. At `w = 1` the body's holding state (which
the scripts and the info bar read) means that no tyre slides, that is passes `SLIDING_GRIP` (0.95)
of its road's grip or more, and no wheel slips along the road.

**At the ground.** The forces act at each tyre's contact point with their whole lever, so the roll
of a bend comes from them; the holding state's roll by the bend's pull (`C-7`) scales with `1 − w`.
A wheel with no load passes no force and changes nothing for the other tyres.

**Steerable axles.** `D-5` and `D-6` still set the angles. A tyre that does not point at the centre
of the turn has a slip angle and passes the force for it, so `D-7`'s reach and the hold at the
turning line act only while `w < 1`.

**Invalid inputs.** A tyre with `F_z <= 0` or a non-finite load passes no force. A step `h <= 0`
changes no state. Any non-finite result makes the tyre pass no force that substep and resets its
`α'`.

| Value | Default | Basis |
|---|---|---|
| `a`, `b` (`CORNERING_LINEAR`, `CORNERING_FALL`) | 15.8 /rad, 1.74e-4 /(N · rad) | *physics*: fit through 4743 N/degree at 23 kN and 6101 N/degree at 53 kN |
| `TWIN_WIDTH` | 0.40 m per side | *physics*: wider than a single 385 mm tyre |
| `STEER_COMPLIANCE` | 0.8 | *tuned*: heavy-vehicle steering lowers the front axle's stiffness by 15 to 30 % |
| `c_s` (`LONGITUDINAL_PER_LOAD`) | 12 | *physics*: common ratio for truck tyres |
| `ρ` (`SLIDING_SHARE`) | 0.9 | *physics*: 0.72 sliding against 0.80 peak measured on a large tyre |
| `v_c` (`SLIDING_SPEED`) | 3 m/s | *tuned* |
| `k_μ` (`PEAK_SCALE`) | `1 / ρ`, about 1.11 | *tuned* to `C-5`: a sliding tyre passes `μ · F_z` |
| `SLIDING_GRIP` | 0.95 | *tuned*: the share of the road's grip past which a tyre counts as sliding |
| `σ` (`TYRE_RELAXATION`) | 0.5 m | *physics*: about the wheel's radius at rated load (Pacejka), 0.52 m for a 295/80 R22.5 city-bus tyre; 0.45 m in a heavy-vehicle model tuned to measurements (Larsson). The 1.22 to 1.57 m measured on a 16.00R20 off-road tyre at 300 kPa is far longer than a road tyre's |
| `HANDOVER_LOW`, `HANDOVER_HIGH` | 1 m/s, 3 m/s | *tuned* |
| `v_min` (`SLIP_SPEED_MIN`) | 1 m/s | *tuned*; below it `w = 0` |

**What it means.** In a quick swerve the rear tyres can reach their limit before the front ones:
the rear swings out little by little and the bus turns more than the steering asks, where before it
followed the steering exactly or slid as a whole. Locked wheels use their whole budget along the
road and pass almost nothing across, so a bus that locks its wheels in a bend goes on wide of it;
an ABS written in the vehicle's scripts, which releases a brake while a wheel turns slower than the
road, keeps the wheels turning and the bus in the bend. A wheel that lifts in a hard bend loses only
its own force, so the bus keeps its path while it leans and either settles back or rolls on over.
In ordinary bends the bus understeers a little, more as the bend tightens: about 1.2° of extra
steering per g on a two-axle coach with twin rear tyres and a third of its weight on the front
axle, from the stiffness that grows less than the load, the twin tyres and the steering's
compliance. A bus whose widths say single rear tyres, or whose `[cog]` puts little weight on the
front axle, steers closer to neutral or oversteers, as its numbers imply (Principle III).

Sources: Dugoff, Fancher and Segel, *An Analysis of Tire Traction Properties and Their Influence on
Vehicle Dynamic Performance* (1970); Pacejka, *Tire and Vehicle Dynamics* (relaxation); Babulal,
Stallmann and Els, *Parameterisation and Modelling of Large Off-Road Tyres for Handling Analyses*
(University of Pretoria; stiffness, sliding grip); Larsson, *Type Vehicle Combinations, HCT Sweden
25.25 to 34 meters* (HVTT 2019; relaxation length of a heavy-vehicle tyre model); Luty, *Influence of the Tire
Relaxation on the Simulation Results of the Vehicle Lateral Dynamics* (Journal of KONES, 2015);
Elsasser, Barickman et al., *Test Track Lateral Stability Performance of Motorcoaches Equipped With
Electronic Stability Control Systems* (NHTSA DOT HS 811 633, 2013; validation targets).

## D-9. The joint damper of a pusher

- **Inputs:** the joint's bend `α` and its rate `α̇`; the speed `v` and curvature `κ` of the section
  in front; the distances `a` from that section's turning line to the joint (negative behind it)
  and `b` from the joint to the turning line of the section behind (its `[rot_pnt_long]`); the
  strength `k` from the rear section's file (`[coupling_pitch_offset]`'s optional second line,
  1 without it).
- **Outputs:** a torque between the two sections about the joint's vertical axis.
- **Module:** `physics/implementation/depot/joint.rs` (`steady_alpha`, `damping`), solved in
  `physics/implementation/train.rs` with the joint's other constraints.
- **Basis:** *physics* (a pusher has a hydraulic damper at its turntable, which its controls
  harden against jackknifing), *tuned* (its values).
- **Status:** in the game, Project Depot Physics only; a pusher's articulation only (a
  `[coupling_front_character]` not type 0 whose joint pitches about a hinge ahead of the ball,
  `[coupling_pitch_offset]` above 0). A puller's joint has no damper. OMSI 2 and Classic have no damper: their rear section follows its joint's
  bend directly (`K-2`).

The joint resists its bending rate with a viscous torque that grows with the speed, and hardens
against bending further once the bend passes the one the track asks for, at any speed:

```text
T = −k · (c · s · α̇ + c_block · w · max(0, α̇ · sign α) · sign α)
s = clamp((|v| − v_0) / (v_1 − v_0), 0, 1)
w = clamp((|α| − α_track − m) / r, 0, 1)
α_track = asin( b · |κ| / √(1 + a² κ²) ) − atan(a · |κ|)
```

`α_track` is the bend of a section behind that runs in its lead's track round the lead's circle:
its own turning line square to the line to the centre. A pusher pulling away hard in a tight bend
pushes its front section round: the joint folds further than that, and the damper hardens against
it. Each part is a soft row of the joint's solver (`softness = 1 / (c h)`), so it is stable at any
damping and substep.

| Value | Default | Basis |
|---|---|---|
| `c` (`JOINT_DAMPING`) | 250 kN m s/rad | *tuned*: a flick of the wheel at 30 km/h leaves no swing at the joint |
| `v_0`, `v_1` (`JOINT_DAMPING_SPEEDS`) | 20 km/h, 40 km/h | *tuned*: a manoeuvring bus bends freely, as a real damper softens at low speed |
| `c_block` (`JOINT_BLOCK_DAMPING`) | 10 MN m s/rad | *tuned*: a pusher pulling away at full lock does not fold in to its stop |
| `m` (`JOINT_BLOCK_MARGIN`) | 3° | *tuned* |
| `r` (`JOINT_BLOCK_RAMP`) | 5° | *tuned* |
| `k` (`[coupling_pitch_offset]`, second line) | 1 | *the file's*: scales both parts; 0 (or below) takes the damper away |

**The strength in the file.** A pusher's joint damper is not the same on every bus, so the rear
section's `.bus` may set how strong it is, as a factor of the defaults above, on a second line of
`[coupling_pitch_offset]`:

```text
[coupling_pitch_offset]
0.785
0.3
```

Without the line the damper is as the table says (`k = 1`), so a file written before it is
unchanged. A weaker damper lets the joint fold further on its own (pulling away at full lock, and
reversing, where it reaches the stop of `[coupling_front_character]` sooner) and leaves more swing
after a flick of the wheel. With the Caio Millennium V O500UA E5 Voith's sections, synthetically
(no game): pulling away hard at full lock the joint reaches 50.6° at `k = 1`, 53.1° at 0.3 and
59.3° at 0.1 (its stop is 62°); reversing slowly at full lock it reaches 56.5° at 1 and the stop at
0.3; after a flick at 30 km/h it swings back 0.0° at 1, 0.4° at 0.3 and 3.3° at 0. Steady bends
are the same at any strength. OMSI 2 skips the whole section, the extra line included.

**What it means.** A pusher whose rear section carries its engine in the tail (its
centre of gravity behind its axle) no longer swings from side to side at the joint after a quick
flick of the wheel: under the tyre forces of `D-8` the rear section's own yaw is lightly damped,
and the damper takes the swing out. A pusher pulling away hard at full lock no longer folds in to
its stop: the joint keeps near the bend of its track and the bus as a whole runs wide instead. In a
steady bend the joint does not move and the damper passes nothing: the bend is the same as without
it.

## D-10. Unsprung axles, tyre springs and suspension types

- **Inputs:** `[mass]`, `[momentofintertia]`, `[cog]`; per axle `achse_feder` (`k`),
  `achse_daempfer` (`c`), `achse_maxforce` (`F_max`), `achse_maxwidth` and `achse_minwidth` (twin
  tyres, as `D-8`), `achse_antrieb`, whether it steers (the front axle, or `D-5`), and the optional
  `achse_suspension` and `achse_steel_share`; the optional `[depot_design_travel]`; per side the
  script variable `Axle_Springfactor` (`s_f`); the empty rest loads of `D-1`.
- **Outputs:** per side the strut travel `s` (handed to the scripts as `Axle_Suspension`) and the
  tyre's load (handed to `C-4`, `C-5`, `C-7`, `D-3` and `D-8`); per axle the script variable
  `Axle_DesignTravel`; the forces on the body.
- **Module:** `physics/implementation/depot/suspension.rs`, chosen in
  `physics/implementation/engine.rs`; the file entries in `omsi-vehicle` (`vehicle.rs`).
- **Basis:** *physics* (two-stage model, measured tyre stiffness, preloaded air spring, leaf
  friction envelope), *estimated* (unsprung masses, tyre damping, leaf friction and its length,
  the mixed default), *reference look* (the design travel 0.118 m).
- **Status:** implemented, in the game, Project Depot Physics only (spec 008). Checked by
  `tests/physics_unsprung_depot.rs` and `tests/physics_suspension_laws.rs`, and tried in the game by
  the maintainer with the recalculated buses (spec 008 quickstart, items 2 to 5): no problem seen.
  The leaf friction and the unsprung masses stay estimates. OMSI 2 and Classic keep `C-3`: the strut
  stands on the ground.

**The axle between the road and the body.** Each side of each axle is a mass `m_s` (half the
axle's) that moves along the body's up axis by the strut travel `s` (positive into the body). It
stands on a tyre spring and carries the strut:

```text
N_t     = max(0, k_t · (t − s + δ_0) + c_t · (ṫ − ṡ))                           (tyre)
N_strut = law(s) + c · ṡ                                    limited to [0, F_max]  (strut)
m_s · (a_p + s̈) = N_t − N_strut − m_s · g_up
```

`t` is `C-3`'s height of the ground over the side's unloaded place, `δ_0` the tyre's static
deflection (the side's empty rest load over `k_t`, so the file's radius stays the radius at rest),
`a_p` the body's acceleration along its up axis at the side, from the substep before, and `g_up` the
part of gravity along that axis. Both dampers are taken implicitly in `ṡ`, so the stiff tyre stage is
stable at the 1/240 s substep. The travel stays within `[−0.15 m, 0.24 m]`: at either end the axle
stops against the body and what it carried goes to the body. The tyre's force, not the strut's, is
the tyre's load, capped at `F_max` for the tyre rules only; the strut's force pushes the body. The
road holds the axle with the whole tyre force: a side asked for more than `F_max` (a laden bus
braking hard in a bend, on its outer front tyre) has its strut give way to the stop, and its axle
never sinks into the road. A beam axle's heave and roll are its two sides.

**The sprung body.** The axles follow the body along, across and in yaw, not up and down nor in
pitch and roll. So the body moves along its up axis with `[mass]` less the axles (the payload of
`D-2` adds to it), and turns in pitch and roll with `[momentofintertia]` less each side's
`m_s · d²` about the centre of gravity (at least 0.3 of the file's, reported below); yaw keeps the
file's.

**Strut laws.** By `achse_suspension`, required (`D-11`): an axle without it runs as `air` and is
reported once per vehicle; the linear law is `coil`'s only:

```text
linear (coil)         law(s) = k · s_f · s − m_s · g
leaf (leaf, leaf_coil) law(s) = k · s_f · s − m_s · g + F_f
air                   law(s) = s_f · P0 + k · (s − t0)
mixed                 law(s) = k_st · s + (1 − share) · s_f · P0 + (k − k_st) · (s − t0)
                       k_st = min(share · P0 / t0, k)
P0 = rest load of the side (D-1, empty) − m_s · g
```

The linear law takes the axle's own weight off the strut, so a bus without entries stands where
`C-3` stands it, at any `s_f`. The side's weight is given back to the body's force and turning
moment where the side is, so the body stands as before about the file's `[cog]`, which is kept.

**Bumps.** The damper works on the travel's rate, between the axle and the body, as a real one
does. `C-3`'s damper worked on the body's own speed (against the world), so a bump never reached the
body through it: under `D-10` a sharp step is felt harder than under `C-3` (on the test bus at
30 km/h over a 5 cm step, about three times the peak at the driver's seat), and a soft bump about
the same. On an air side `s_f` is the spring's pressure over its nominal one:
at 1 the empty side stands at the design travel `t0`, and the engine never levels or kneels; the
scripts do, through `s_f`. `t0` is `[depot_design_travel]` (metres, `0 ≤ t0 < 0.24`) or 0.118 m,
the sag of a 1.45 Hz spring under `C-3`. A mixed side's `share` is `achse_steel_share` (0.5 by
default); `s_f` acts on its air part only. `P0` follows the side's rest load as the train's
joints share it (`C-9`), and so does the tyre's static deflection `δ_0`.

The leaves' friction follows the travel (Fancher's envelope):

```text
F_f ← F_env + (F_f − F_env) · exp(−|Δs| / β)
F_env = +F_c while s grows, −F_c while it shrinks;   F_c = 0.05 · P0
```

| Value | Default | Basis |
|---|---|---|
| `k_t` single tyre / twin pair (`TYRE_K_SINGLE`, `TYRE_K_TWIN`) | 1.7 / 2.3 MN/m | *physics*: Magweba 2019, Kong et al. 2014 |
| tyre damping ratio (`TYRE_ZETA`) | 0.05 | *estimated*: Cebon 1999 |
| `m_axle` steered / driven / free twin / free single | 0.8 / 1.8 / 1.5 / 0.9 t, times the rated load (a side's `achse_maxforce` over g) over 7.5 / 11.5 / 10 / 7.5 t, within 0.6–1.4, within 0.2–2.5 t | *estimated* |
| `t0` (`DESIGN_TRAVEL_REF`) | 0.118 m | *reference look* |
| leaf friction share, length (`LEAF_FRICTION_SHARE`, `LEAF_BETA`) | 0.05, 10 mm | *estimated*: Fancher et al., SAE 800905, 1980; Hryciów et al. 2018; a bus's few-leaf (parabolic) pack. With a multi-leaf lorry pack's 0.10 over 2 mm the leaves stuck through a bus's whole pitch: about 2.4 Hz on springs of 1.8 Hz, stopped in one swing |
| mixed steel share (`MIXED_STEEL_SHARE`) | 0.5 | *estimated* |

The script variable `Axle_DesignTravel_<n>` reads `−t0` on an air or mixed axle and 0 on the
others, rewritten every frame, with the sign of `Axle_Suspension`: a levelling script holds the one
at the other by moving `Axle_Springfactor`. An entry that cannot be read keeps today's law, a share
outside 0 to 1 is clamped, a design travel out of range falls back to 0.118 m, a steel rate above
`k` is limited, and each is reported once.

**What it means.** A bump reaches the axle first: it hops quickly in its own 8–15 Hz while the body
rises later and more gently. The wheels move in their arches against the body. An air-suspended
bus stands at its design height, sinks softly when people board, and its scripts level and kneel it;
a leaf-sprung bus sinks with its load and feels stiff over small bumps and gives over large ones.

## D-11. Beam axle roll

- **Inputs:** per axle `achse_suspension`, the optional `achse_spring_track` (`t_s`, m),
  `achse_roll_centre` (`h_rc`, m over the road), `achse_antiroll` (`K_bar`, kN·m/rad) and
  `achse_rebound_share` (`r`), `achse_daempfer` (`c`), `achse_maxwidth` and `achse_minwidth` (the
  tyre track `t_t`), the wheel radius; the two side states of `D-10`; the tyres' side forces (`D-8`).
- **Outputs:** the strut force at each spring, on the body at `±t_s/2` and on the two sides by the
  beam's lever; the bar's moment on body and axle; the tyres' side forces on the body at the roll
  centre, and their moment on the axle's tyres.
- **Module:** `physics/implementation/depot/beam_axle.rs` (the beam, `BeamAxle` in
  `physics/domain/beam_axle.rs`), built with the axles of `D-10` (`depot/suspension.rs`), the sides
  stepped in `physics/implementation/suspension.rs` and the roll centre taken in
  `physics/implementation/tyre.rs`; the file entries in `omsi-vehicle` (`vehicle.rs`).
- **Basis:** *physics* (beam statics, the roll centre of a solid axle: Gillespie, *Fundamentals of
  Vehicle Dynamics*, SAE 1992), *estimated* (the defaults by type: generic steel values of the Main
  Roads WA SRT Calculator user guide; Dixon, *The Shock Absorber Handbook*, 2007; Kong et al. 2014).
- **Status:** implemented for every axle with two sides (spec 010 phases 3 and 4): each entry the
  file gives, kept in its range, and for each it lacks its type's and role's default below.
  `achse_suspension` is required: an axle without it runs as `air`, reported once per vehicle.

**Why.** A real bus's beam axle carries its springs inboard of its tyres, passes the tyres' side
forces to the body at its roll centre (the spring eyes, a Panhard rod or links, well above the
road), usually has an anti-roll bar, and its dampers are stronger in rebound than in bump. With
physical inertia and none of these, a leaf bus rolls back from a bend in about a quarter of a second
and an air bus leans about 11° per g and swings past upright.

**The beam.** The two sides of `D-10`, at the tyre track, are the beam's heave and roll:

```text
z      = (s_L + s_R) / 2            φ_a = (s_L − s_R) / t_t
s_sp,L = z + (t_s/2) · φ_a          s_sp,R = z − (t_s/2) · φ_a
```

Each strut works on its spring's travel `s_sp` with the law of `D-10`. Its force reaches the body at
`±t_s/2` and the two sides by the beam's lever: `F · (1/2 ± t_s/(2 t_t))` on the near and far side.
With `t_s = t_t` this is `D-10` exactly.

**The bar.** `M_bar = K_bar · (φ_body − φ_a)`, on the body and, opposite, on the axle's two sides
(`±M_bar / t_t`). It passes no load at rest.

**The roll centre.** Each tyre's side force `F_y` reaches the body at `h_rc` over the road instead
of at the contact. Its moment about that point stays on the axle and moves load between the tyres:
`±Σ F_y · h_rc / t_t`. The body rolls by `m · a_y · (h_cg − h_rc)`; the axle's total load transfer is
unchanged.

**The damper.** `achse_daempfer` is the mean: bump `2c · (1 − r)`, rebound `2c · r`. The damping part
may take the strut's force below zero (it pulls the body down in a fast extension); the spring part
keeps `D-10`'s limits.

**How it is stepped.** The two sides keep their own step of `D-10`. With `a = (1 + ρ)/2`,
`b = (1 − ρ)/2` and `ρ = t_s/t_t`, the springs read at a side act on the travel
`(a² + b²) · s_near + 2ab · s_far`: exact for the linear part of each law, and with `ρ = 1` the
side's own travel, so the body takes the side's force where the tyre stands. Each damper works by its
own spring's rate (`a · ṡ_near + b · ṡ_far`): the side's own rate is taken in its new speed, the far
side's at the start of the substep. The bar is a spring `K_bar / t_t²` on the two sides' travel
difference (their relative roll), taken in the side's new speed. The roll centre's moment is the
tyres' side force of the substep before, as a force `±h_rc · F_y / t_t` on the two sides.
While the tyres hold and the body follows them (the bend's pull at `[cog]` rolls it, `C-7`), the
pull stands for the tyres' side force: it is shared over the beam axles by their load at rest and
taken up to their roll centres, and the hold's own forces (which scrub against each other on a
steered tag axle) are left out.

**Defaults** (each entry an axle lacks; all *estimated*). Air takes in `air`, `mixed` and an axle
without a type; steel `leaf`, `coil` and `leaf_coil`. The steered axle is the one the driver steers;
a steerable axle is one of `D-5` (a self-steering or steered tag axle); a driven axle has drive.

| Value | Steered axle | Driven axle | Other rigid axle | Steerable axle |
|---|---|---|---|---|
| spring track, steel | 0.80 m | 0.97 m | 0.97 m | 0.97 m |
| spring track, air | tyre track − 0.75 m (twin tyres − 0.80 m) | same | same | same |
| roll centre | hub height | hub + 0.20 m | hub + 0.20 m | hub + 0.20 m |
| bar, steel | 3.0 × the springs' roll stiffness | 2.0 × | 2.0 × | none |
| bar, air | 2.4 × | 1.8 × | 1.0 × | none |
| rebound share | 0.75 | 0.75 | 0.75 | 0.75 |

The bars are larger than spec 010's first estimates (research R-6: 1.2 and 0.1 × on steel,
1.0 × on air): with those a leaf V1 rolled about 10°/g and an air one 9°/g, above the 3 to 8°/g of a
real bus. With these, a V1 with physical inertia rolls 4.5°/g on leaf, 5.0 on coil, 5.5 on air and
3.1 on mixed (`tests/physics_beam_axle.rs`). After a sudden let-go the body still swings about a
third to a half past upright: that comes from the tyres' side force reversing, not from the dampers
(SC-003 stays open).

**Results** (spec 010). Classic traces identical; every Depot vehicle trace moves (its axles now run
on a type and on beam defaults). A steady bend rolls a bus 3 to 8°/g on every type's defaults; the
rest pose is the same as with neutral entries within 5 mm and 0.05°; the dampers' rebound share
splits the swing's decay as its closed form says within 10 %; any frame rate rolls alike. The
physics calculator's closed form (springs and bar in series with the tyres, side forces at the roll
centres, the body swinging free about the ground) agrees with the engine within 10 % in roll per g
and roll frequency. Open: after a sudden let-go the body swings 34 to 60 % past upright (SC-003),
and the free roll runs at 0.5 to 0.6 of the bounce frequency, below the 0.6 to 0.9 of real buses:
the body swings about the ground, because the tyres' contact points move with it. Timing: a bus on
defaults costs what one with entries does, +3 to 4 % of the physics step over `D-10` alone.

The springs' roll stiffness is `2 · k · (t_s/2)²`. Out of range (spring track 0.3 m to `t_t`, roll
centre 0 to the `[cog]` height less 0.1 m, bar 0 to 10 000 kN·m/rad, share 0.5 to 0.95): kept in
range and reported once per vehicle.

## D-12. Rolling over

- **Inputs:** which wheels touch the ground; the body's up axis; the `[boundingbox]` (without one,
  half the widest `achse_maxwidth`); the ground under the centre of gravity.
- **Outputs:** whether OMSI's per-frame damping takes the body's roll rate (`C-8`); a body that has
  tipped over, lying on its side with its physics stopped (`RigidBody::tipped`).
- **Module:** `physics/implementation/depot/rollover.rs` (`roll_damped`, `lay_down`), chosen in
  `physics/implementation/engine.rs` (`damps_roll`, `EngineState::tip_over`) and applied in
  `physics/implementation/body.rs` (`end_substep`) and `train.rs` (`step_train_with`, `slice`).
  The state (`Rollover`: the sides' reach, whether it lies tipped) is kept in
  `EngineState::Depot`.
- **Basis:** *physics* (a body turning about the tyres of one side is not held by its springs), *tuned*
  (the angle of the safety net, the lying pose).
- **Status:** checked by unit tests (`physics_rollover.rs`); not yet tried in the game. OMSI 2 damps the
  roll rate every frame whatever touches the ground, and Classic keeps that and its safety net.

OMSI's damping of pitch and roll (`C-8`) works like a damper on the body: under it a bus came back
upright from 10 to 17° past the angle at which its centre of gravity stands over its tyres. Under
Project Depot Physics the roll rate is not damped while every wheel of one side is off the ground;
the pitch rate keeps the damping.

A body whose up axis leans past the safety net's 72.5° (`C-8`) has tipped over. It is laid on the side
it fell to, square on the ground: its heading kept, its pitch gone, its centre of gravity as high over
the ground under it as that side of the `[boundingbox]` stands from it. From then on the whole train
stands still and takes no collisions, until it is placed again (the Esc menu's "Put back on its
wheels", or any other placing).

```text
damped(roll) = not (all wheels with x < cog_x off the ground  or  all wheels with x > cog_x off the ground)
lying: bank = ±90° (the side of the fall), z_cog = ground + (bb side − cog_x) on that side
```

Open: the body does not touch the ground before it tips over; the tyres still stand on the ground
under their hubs, so a bus leans a little past its static tipping angle before it falls; a tipped
section stops its whole train.

## Further `D-*`

A later override that its check in OMSI 2 shows is a difference adds its own id here.
