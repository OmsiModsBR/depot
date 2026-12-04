# Research: unsprung mass, tyre spring and suspension types (spec 008)

Code read at `main` `bf1bd82` (merged into the spec branch). `.ai/.specify/extensions.yml` does not
exist, so no hooks ran.

## R-1. Rule number

**Decision**: the rule is `D-10` in `docs/physics/depot-model.md`.

**Rationale**: `D-8` is the Dugoff tyre model (spec 007) and `D-9` is the pusher's joint damper, both
on `feat/dugoff-tyres` (PR #925 merged there). The next free id is `D-10`.

**Alternatives considered**: `D-9` as the spec first said; taken.

## R-2. Today's strut and where the axle goes

Today (`physics/implementation/suspension.rs`, `RigidBody::wheel_contacts`) each `RigidWheel` is one
side of an axle. The strut pushes `min(k · sf · t − c · v_up, F_max)` on the body, where `t` is how far
the ground lies above the side's unloaded place, measured straight up from the model's origin plane
under the wheel. The same force is the tyre's load (`Contact::grip`, `w.load`). `w.compression` is
`t` clamped to `[−DROOP, F_max / k]`, and `Axle_Suspension` reads `−compression`.

**Decision**: under Project Depot Physics each side gets a vertical state of its own: `s`, the strut
travel (the side's hub above its unloaded place, along the body's up axis, positive pushed into the
body), and its rate `ṡ`. The ground query, the step, the walls and the tyre contact stay where they
are; only the vertical force chain changes:

```text
road  --tyre spring k_t, damper c_t-->  side (mass m_s)  --strut law (R-7..R-10)-->  body
```

- Tyre force: `N_t = max(0, k_t · δ + c_t · δ̇)`, `δ = t − s + δ_0`, where `t` is today's ground
  height over the unloaded place and `δ_0` the tyre's static deflection (R-5). It is capped by
  `achse_maxforce` as today (FR-009) and is what the tyre force rules receive.
- Strut force on the body: the type's law of `s` and `ṡ` (R-7..R-10), plus the damper
  `achse_daempfer · ṡ`, capped at `achse_maxforce`, never a pull.
- Side's motion along the body's up axis: `m_s · s̈ = N_t − N_strut − m_s · a_up`, with `a_up` the
  body's acceleration along its up axis at the attachment (gravity included), from the last substep.

**Rationale**: it keeps every other part of the substep (contacts, envelope, walls, tyre forces, joint
solver) untouched, so Classic and the rest of Depot do not move (FR-012, FR-014, Principle X).

**Alternatives considered**: a separate rigid body per axle in the joint solver (more state and
constraints, heavier, re-runs the solver passes); a world-frame height for the side (needs the body's
horizontal motion copied into it each substep).

## R-3. Beam axle as two sides

**Decision**: a beam axle's heave and roll are carried by its two sides' `s`, each with half the axle's
unsprung mass. This is exact for an axle whose roll inertia is its mass at the wheel track
(`m · (track / 2)²`); a real beam axle's mass sits partly nearer the middle, so its roll inertia is a
little lower. The difference shifts the axle's roll hop by a few percent, within SC-002's band.

**Rationale**: two independent sides need no coupling term and no new solver; the axle's roll is
`(s_R − s_L) / track`, which FR-011 and SC (User Story 3) read.

**Alternatives considered**: heave + roll states with a roll gyration radius (one more constant and a
2x2 coupling per axle, no visible gain).

## R-4. Mass and inertia split (FR-005, FR-006)

**Decision**: the axles follow the body along and across, and in yaw; they do not follow it up and
down or in pitch and roll. So:

- Translation along the body's up axis uses the sprung mass `[mass] − Σ m_axle`; along and across,
  the whole `[mass]`.
- Pitch and roll inertia: `[momentofintertia]` less each side's `m_s · d²` about the centre of gravity
  (`d` its distance in the plane of that rotation); yaw inertia stays the file's.
- The sprung centre of gravity moves by `−Σ m_s · r_s / m_sprung` in height and length (the axles sit
  low, so the sprung body's centre is a little higher).
- Floor: the sprung pitch or roll inertia is at least `INERTIA_FLOOR_SHARE` (0.3) of the file's;
  below it, the floor applies and the file is reported once (Principle IV).

**Rationale**: matches spec FR-006 ("the axles' share is taken out") for the motions the axles do not
share, and leaves the turning (yaw), where they do follow, as today.

**Alternatives considered**: taking the share out of yaw too (would make the bus turn more easily
than its whole mass allows).

## R-5. Tyre stiffness and damping (FR-007)

**Decision**:

| Default | Single tyre | Twin tyres (one side) |
| --- | --- | --- |
| `k_t` vertical stiffness | 1.7 MN/m | 2.3 MN/m |
| `ζ_t` damping ratio on the side's mass | 0.05 | 0.05 |

`c_t = 2 · ζ_t · sqrt(k_t · m_s)`. Twin tyres are recognised as spec 007 does (from `achse_maxwidth`
and `achse_minwidth`). The static deflection `δ_0 = (P_rest_side) / k_t`, where `P_rest_side` is the
side's empty rest load (`D-1`, which already includes the axle's weight), so the file's tyre radius
stays the radius at rest (FR-008).

**Rationale**: Magweba (2019, Wits) measured 1.86/1.55 MN/m (loading/unloading) for a single
385/65 R22.5 and 2.55/2.03 MN/m for a pair of 315/80 R22.5; the means are 1.7 and 2.3 MN/m. Kong et
al. (2014) report 1.6 MN/m per wheel position on an 11.3 m bus. A radial tyre's own damping is small;
0.05 keeps the hop damped mostly by the strut's damper, as in the ride literature (Cebon 1999).

**Alternatives considered**: the spec's first guess of 0.8 to 1.2 MN/m (from older bias-ply data:
too soft for today's radial bus tyres, it would lower the hop to 6–7 Hz, below the 8–15 Hz band).
The spec's assumption is corrected to these values.

## R-6. Unsprung mass defaults (FR-004)

**Decision**: per axle, from what the file says:

| Kind | Base mass | Reference rated load |
| --- | --- | --- |
| Steered (front, or spec 004 steerable) | 0.8 t | 7.5 t |
| Driven (`achse_antrieb`) | 1.8 t | 11.5 t |
| Free, twin tyres (tag, rear section) | 1.5 t | 10 t |
| Free, single tyres | 0.9 t | 7.5 t |

`m_axle = base · clamp(F_rated / F_ref, 0.6, 1.4)`, where `F_rated` is one side's `achse_maxforce`
over `g`: the physics calculator writes each side's limit as the whole axle's rated weight, so a
strut may carry the axle's full load alone (a wheel on a kerb). Each side carries half. Outside `[0.2 t, 2.5 t]` the value is clamped
and reported (FR-004 edge case).

**Rationale**: the bases are the calculator's estimates (wheels, tyres, hubs, brakes, beam, half the
springs and dampers; a driven axle adds the differential and hub reductions). The literature surveyed
(Kulakowski et al. 2002, transit bus model; Siddiqui 2000) gives the model but no printed masses;
the ratio of unsprung to axle load these values give (about 0.11 to 0.16) is the usual range for
heavy vehicles (Cebon 1999). Scaling by the rated load lets a minibus (V9) get lighter axles.

**Alternatives considered**: a new `.bus` key (rejected in clarification, FR-004); a fixed share of
the axle load (would follow the passenger load, which is wrong: the axle does not get heavier).

## R-7. Air spring law (FR-019 to FR-021)

**Decision**: on an air-sprung side, with `P0` the side's nominal strut load:

```text
N_strut = sf · P0 + k · (s − t0) + c · ṡ        limited to [0, achse_maxforce]
P0      = P_rest_side − m_s · g                  (computed once, when the body is built)
```

`sf` is the side's `Axle_Springfactor`, `k` its `achse_feder`, `t0` the design travel (R-11). `P0` is
the strut's share: the axle's own weight stands on the tyre, not on the spring.

**Rationale**: the design doc agreed with the maintainer (2026-12-04): pressure carries the weight,
`k` is the stiffness about the design height, the engine never levels (FR-021). At `sf = 1` and empty,
`s = t0` exactly.

**Alternatives considered**: progressive air spring stiffness (out of scope).

## R-8. Steel springs and today's law (FR-008, FR-022)

**Decision**: an axle without a type entry, and the steel part of every type, keep today's
linear-from-zero law `k · sf · s`. A leaf spring adds interleaf friction (R-9); a coil adds nothing.

## R-9. Leaf friction (FR-022)

**Decision**: a friction force `F_f` per side, in series with nothing (it adds to the strut force), that
follows Fancher's exponential envelope with the travel:

```text
F_f  ← F_env(ṡ) + (F_f − F_env(ṡ)) · exp(−|Δs| / β)
F_env = +F_c when s is growing, −F_c when it is shrinking
F_c  = μ_leaf · P_rest_strut            (μ_leaf = 0.10 default)
β    = 2 mm
```

Below the breakaway (`|ΔN| < F_c`) the leaf pack barely moves (its stiffness there is about `F_c / β`
plus `k`); above it, it slides and draws a load-unload loop of width `2 · F_c`.

**Rationale**: Fancher, Ervin, MacAdam and Winkler (SAE 800905, 1980) introduced this envelope form;
the abstract confirms that the damping force grows with amplitude and static load and does not depend
on frequency (0–15 Hz), which the form reproduces. Hryciów, Krasoń and Wysocki (Eksploatacja i
Niezawodność 20(4), 2018; 23(3), 2021) measured interleaf friction coefficients of 0.12 to 0.15 for
clean leaves and 0.31 to 0.37 for rusty ones. The share `0.10` of the static load for the whole pack
is an estimate in the range those coefficients give for a multi-leaf pack. `β` is an estimate too.
Both are named constants, marked *estimated* in `D-10`, and checked in the game (SC-010).

**Alternatives considered**: a plain Coulomb switch (chatters at rest, needs a stick threshold); a
velocity-dependent `μ` (the LS-DYNA form of Hryciów 2021, needs a velocity scale that is not given).

## R-10. Mixed springs (FR-023)

**Decision**:

```text
k_steel = min(share · P0 / t0, k)          (reported when the min bites)
k_air   = k − k_steel
N_strut = k_steel · s · sf_steel + (1 − share) · sf · P0 + k_air · (s − t0) + c · ṡ
```

`sf_steel = 1` (the script's factor acts on the air part only). `share` is the entry's steel share,
0.5 when absent. A mixed side has no leaf friction.

**Rationale**: clarified with the maintainer (2026-12-04): `achse_feder` is the total rate about the
design travel. The steel spring carries `share · P0` at `t0`. Air-and-steel combinations on buses
use parabolic or single leaves with little friction; a friction default would be a guess on top of a
guess.

**Alternatives considered**: friction on the steel part of a mixed side (no data).

## R-11. Design travel (FR-020, FR-024)

**Decision**: a new per-vehicle section in the `.bus` file:

```text
[depot_design_travel]
0.118
```

One value line, a length in metres (decimal comma accepted, as everywhere in the file). Without the
section, `t0 = 0.118`. Valid: `0 ≤ t0 < BUMP` (0.24 m, the travel at which the axle meets the body's
stop, R-13). Anything else (not a number, negative, at or past the stop) falls back to 0.118 and is
logged with the file and line (Principle IV). A section given twice keeps the first, as
`achse_steer_*` does.

**Rationale**: a section is the file's usual form for a vehicle-wide value (`[mass]`, `[cog]`); the
`depot_` prefix says it is the Depot's own and keeps it from colliding with a later OMSI or openOMSI
keyword. OMSI 2 skips sections it does not know (checked in the game in phase 1, as spec 004 did for
`achse_steer_*`).

**Alternatives considered**: centimetres (the file's lengths are all metres); a per-axle key (asked
for later, if at all).

## R-12. Type entry (FR-018)

**Decision**: two optional lines inside `[newachse]`, read as `achse_steer_*` are:

```text
achse_suspension
air                 (air | mixed | leaf | coil | leaf_coil)
achse_steel_share
0.5                 (mixed only; 0 to 1)
```

An unknown word: the axle keeps today's law and the file is reported. A share outside 0..1 is
clamped and reported; a share on a non-mixed axle is ignored and reported. `leaf_coil` behaves as
`leaf` (the coil adds stiffness that `achse_feder` already holds; the friction is the leaves').

**Rationale**: same form, same parser path and same OMSI 2 check as spec 004's per-axle keys.

## R-13. Integration and stability (FR-013, SC-008)

**Decision**: the side's state is stepped in the existing substep (`SUBSTEP_DT` = 1/240 s),
semi-implicitly, with both dampers (tyre and strut) taken implicitly in the side's own velocity:

```text
ṡ_new = (ṡ + h · (F_spring_terms / m_s)) / (1 + h · (c + c_t) / m_s)
s_new = s + h · ṡ_new
```

With the defaults the hop is `ω ≈ sqrt((k_t + k) / m_s)` ≈ 70 rad/s at most, so `h · ω ≈ 0.3`, well
inside the semi-implicit limit of 2. The implicit dampers keep a file with a very large
`achse_daempfer` on a light axle stable. The side's travel is held within `[−DROOP, BUMP]`; at the
`BUMP` end a stiff stop (`WALL_K`-like) with full damping stops the axle against the body, and its
force goes to the body (the axle never passes through the body, edge case "strut at full travel").
A frame spike is split into substeps as today (`FRAME_DT_MAX`, `SLICE_DT`); a pause steps nothing.

**Alternatives considered**: a smaller substep for the axles only (more code, not needed at these
frequencies).

## R-14. Rest placement (FR-008, SC-004, SC-011)

**Decision**: when a body is placed (`RigidBody::place`, `place_train`), each side starts at its rest
travel and rate 0:

- no type, steel: `s_rest = rest_load / (k · sf)`, today's (the tyre deflection `δ_0` is inside
  the file radius);
- air: `s_rest = t0`; mixed: `s_rest = t0` too (both parts balance there by construction).

Today's `D-1` body height is `t = rest_load / (k · sf)`; with the axle's weight on the tyre the
strut carries less, so the linear and leaf laws take the side's own weight off the strut:
`k · sf · s − m_s · g`. At rest the strut then stands at `rest_load / (k · sf)` as today, at any
`sf`, and the body stands where it stands today (SC-004). The stiffness about rest is still
`k · sf`. (For air and mixed, the height is `t0` by definition.)

**Rationale**: no bus changes its rest pose when the feature lands, except the air ones, which move to
their design travel on purpose.

## R-15. Scripts (FR-010, FR-021, FR-025)

**Decision**:

- `Axle_Suspension_{a}_{s}` reads `−s` (today's sign: negative = compressed), with `s` the strut
  travel between body and axle side.
- `Axle_Springfactor_{a}_{s}` keeps its path into `RigidWheel::spring_factor`; its meaning per type is
  R-7, R-8, R-10.
- New per-axle variable `Axle_DesignTravel_{a}`, written by the game before each script frame with
  `−t0` on air and mixed axles and `0` elsewhere; a script's write is overwritten on the next frame
  (read-only in effect). It is resolved like the other `Axle_*` names (`program.var`), so a script
  that does not declare it costs nothing. In OMSI 2 an undeclared name in a script reads 0.

**Rationale**: same sign as `Axle_Suspension`, so a levelling script compares the two directly.

## R-16. Engine dispatch and Classic identity (FR-014, SC-001)

**Decision**: one new `Engine` rule, `Engine::strut(self, wheel, ...)`, picks today's strut path
(Classic, and nothing else) or the Depot one (`depot/suspension.rs`, new). The Classic branch keeps the
current code byte for byte. Classic ignores the new file entries (they are parsed into `Axle` and
`Vehicle`, and only the Depot path reads them). `scripts/physics-trace-diff.sh` checks the Classic
traces.

## R-17. AI

**Decision**: loose AI vehicles run as rigid bodies under the engine of the session, so they get the
model (FR-015). The kinematic AI on its route (`DA-*`) is untouched; its drawn wheels keep
`ai_deltaheight` and `kinematic_rest_sag`.

## R-18. Performance (SC-009, Principle VII)

Per side and substep: a tyre force, a strut law, one implicit update; a leaf side adds one `exp`.
About 30 flops per side, 20 sides on the largest vehicle: negligible against the contact search.
Measured before and after with `examples/handling.rs --bench` (added by spec 007 phase 2; added here if that has not landed) on the reference articulated bus (V5)
in each code PR.

## R-19. Calculator (FR-017)

The calculator is the maintainer's HTML page (project file, not in the repository). Its changes are
delivered with the last phase, outside the code PRs: unsprung mass per axle (R-6), two-stage
frequencies, type and steel share per axle, optional design travel field, `[depot_design_travel]` and
`achse_suspension` / `achse_steel_share` written on save.

## R-20. Sources

- Cebon, D., *Handbook of Vehicle-Road Interaction*, Swets & Zeitlinger, 1999.
- Fancher, P., Ervin, R., MacAdam, C., Winkler, C., *Measurement and representation of the mechanical
  properties of truck leaf springs*, SAE 800905, 1980.
- Hryciów, Z., Krasoń, W., Wysocki, J., *The experimental tests on the friction coefficient between
  the leaves of the multi-leaf spring*, Eksploatacja i Niezawodność 20(4), 2018, 682–688.
- Hryciów, Z., Krasoń, W., Wysocki, J., *Evaluation of the influence of friction in a multi-leaf
  spring on the working conditions of a truck driver*, Eksploatacja i Niezawodność 23(3), 2021,
  422–429.
- Kong, X. et al., bus tyre vertical stiffness, 2014 (as cited in the spec).
- Kulakowski, B. et al., *Computer modeling of transit buses in assessing road damaging potential*,
  7th International Symposium on Heavy Vehicle Weights and Dimensions, Delft, 2002.
- Magweba, *Characterising the stiffness and hysteresis of single and dual truck tyres*, MSc
  research report, University of the Witwatersrand, 2019.
- Siddiqui, S., MSc thesis, Concordia University, 2000 (bus bounce 1.0–1.5 Hz, axle hop 8–15 Hz).
