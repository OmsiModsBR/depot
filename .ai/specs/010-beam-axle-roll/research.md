# Research: Beam axle roll in Project Depot Physics

Code read at `main` `925a233` (spec 008 and the leaf friction fix #988 merged). Values marked
*estimated* are named constants, checked in the game (SC-009).

## R-1. What the simulation found (baseline)

**Decision**: the baseline for every check is the synthetic V1 (12 m, 10.2 t, `[cog]` height 1.2 m)
with calculator springs and a physical roll inertia (13 t·m²), at 36 km/h, steering 0.25 held then
let go.

| Type | Roll per g | Back from the bend | Pitch |
| --- | --- | --- | --- |
| leaf 1.8 Hz | 4.6°/g | snaps across in ~0.25 s | ~2.4 Hz before #988, ~1.6 Hz after |
| air 1.15 Hz | 11.3°/g | ~0.7 Hz, 35 % past upright, swings again | ~1.0 Hz |
| mixed 1.6 Hz | 5.9°/g | ~0.7 Hz, ~38 % past upright | ~1.25 Hz |

A temporary engine change (not kept) showed the gaps must close together: springs moved inboard to
0.55 m alone gave 12°/g; with the roll centre also raised to about 0.7 m, 3.9°/g.

## R-2. Roll targets

**Decision**:

- **Roll per g** at a steady 2.8 m/s²: 3 to 8°/g for every type (*estimated*: the range Gillespie
  1992 gives for road vehicles widened for buses' high centre of gravity; no published city bus
  value was found).
- **Roll frequency against bounce**: the body's free roll frequency lies between 0.6 and 0.9 times
  its bounce frequency. Kong, Omar, Chua and Abdullah (Advances in Mechanical Engineering 2014)
  measured a city bus on parabolic leaf springs with anti-roll bars at 2.37 Hz roll for 2.85 Hz
  bounce (0.83). Today's Depot leaf bus rolls faster than it bounces.
- **Overshoot**: let go after the bend, the body passes upright by at most 20 % of its steady roll
  and settles (under 0.1°) within 3 s.

**Rationale**: an absolute roll frequency would be a guess (Kong's bus is stiffer than a calculator
bus); the ratio to bounce carries over between buses. The "0.8 Hz" of OMSI-tuned buses is a look, not
a measurement, and is not a target.

**Alternatives considered**: matching OMSI-tuned inertia (rejected: compensation, Principle III).

## R-3. Beam axle as the two sides' travels

**Decision**: keep `D-10`'s two side states at the tyre track (`s_L`, `s_R`, masses `m_s`); read them
as the beam's heave `z = (s_L + s_R)/2` and roll `φ_a = (s_L − s_R)/t_t` (`t_t` the tyre track). The
strut of each side acts at the spring track `t_s`, where its travel is
`s_spring = z ± (t_s/2)·φ_a`, and its force `F` is handed back to the two sides by the beam's lever:
`F·(1/2 ± t_s/(2 t_t))` on the near and far side. The body takes `F` at `±t_s/2`.

**Rationale**: two point masses at the tyre track already give a beam's heave mass and a roll
inertia `m_axle·(t_t/2)²`, close to a real axle's; the spring track only changes where the strut
grips. No new state, the implicit side step of `D-10` stays, and with `t_s = t_t` the law is
`D-10`'s exactly (tested).

**Alternatives considered**: a new heave-roll state per axle (same physics, more code); moving the
tyres to the spring track (wrong load transfer and wheel lift, FR-009).

## R-4. Roll centre

**Decision**: the side force `F_y` of each tyre reaches the body at the roll centre height `h_rc`
over the road, not at the contact. The moment `F_y·h_rc` stays on the axle and moves load between its
tyres: `±F_y·h_rc/t_t` on the two sides' tyre balance (the beam's jacking).

**Rationale**: Gillespie 1992, solid axles: the lateral link (leaf spring eyes, Panhard rod,
four-link) sets the roll centre; the body rolls by `m·a_y·(h_cg − h_rc)`, while the total load
transfer stays `m·a_y·h_cg/t_t`.

**Defaults** (*estimated*, from the generic steel values of the Main Roads WA SRT Calculator user
guide: roll centre −0.02 m from the axle centre on a steer axle, +0.20 m on a drive axle):

| Type | Steered axle | Other axles |
| --- | --- | --- |
| leaf, coil, leaf_coil | hub height | hub height + 0.20 m |
| air, mixed | hub height | hub height + 0.20 m |

Hub height is the file's wheel radius. Kept within 0 and the body's `[cog]` height less 0.1 m.

## R-5. Spring track

**Decision** (*estimated*):

| Type | Steered axle | Other axles |
| --- | --- | --- |
| leaf, coil, leaf_coil | 0.80 m | 0.97 m |
| air, mixed | 0.75 × tyre track | 0.75 × tyre track |

Steel values are the SRT Calculator's generic steer and drive "suspension track width". Air
bellows sit nearer the wheels: 0.75 of the tyre track (*estimated*, no published bus
value found). Kept within 0.3 m and the tyre track.

## R-6. Anti-roll bar

**Decision**: the bar is a roll stiffness `K_bar` (kN·m/rad) between body and axle, acting on
`φ_body − φ_a`. Default as a share of the springs' own roll stiffness `K_s = 2·k·(t_s/2)²` of the
axle (*estimated*, from the SRT Calculator's generic steel totals: steer 130 kN·m/rad against
59 kN·m/rad from its springs, drive 520 against 470):

| Type | Steered axle | Other axles |
| --- | --- | --- |
| leaf, coil, leaf_coil | 1.2 × K_s | 0.1 × K_s |
| air, mixed | 1.0 × K_s | 1.0 × K_s |

Air buses carry bars on both axles (the low-roll-stiffness air case of the SRT guide; Kong's leaf bus
has bars front and rear). The bar is linear; it passes no vertical load at rest.

## R-7. Rebound share

**Decision**: `achse_daempfer` is the mean damping `c`; bump `2c·(1−r)`, rebound `2c·r`. Default
`r = 0.75` for every type (*estimated*). On every axle with a rebound share (all of them, FR-007)
the damping part may take the strut's force below zero (FR-006); the spring part keeps `D-10`'s
limits.

**Rationale**: Dixon, *The Shock Absorber Handbook* (Wiley 2007): rebound commonly 2 to 3 times bump
on road vehicles (r 0.67 to 0.75). Kong 2014 measured 2840 N rebound against 450 N bump at 0.1 m/s on
the bus's front damper (r ≈ 0.86).

## R-8. Required type and its fallback

**Decision**: under Project Depot Physics `achse_suspension` is read for every axle; the law of
`D-10` and the defaults above come from it. An axle without it runs as `air` (the air law at the
design travel, the air defaults) and is reported once per vehicle (FR-018). The "no entry" linear
law (`SuspensionLaw::Linear` for `None`) is removed; `coil` keeps the linear law.

**Consequence**: every Depot trace moves, Classic stays identical; the moved traces are listed with
their reason (SC-001). Mods without the entry change stance (air sag at 0.118 m).

## R-9. New entries

**Decision**: per axle, optional, inside `[newachse]`, read only by Project Depot Physics
([contracts/bus-entries.md](contracts/bus-entries.md)):

| Entry | Unit | Range | Meaning |
| --- | --- | --- | --- |
| `achse_spring_track` | m | 0.3 to the tyre track | distance between the axle's two springs and dampers |
| `achse_roll_centre` | m over the road | 0 to `[cog]` height − 0.1 | where side forces reach the body |
| `achse_antiroll` | kN·m/rad | 0 to 10 000 | anti-roll bar |
| `achse_rebound_share` | 0 to 1 | 0.5 to 0.95 | share of damping in rebound |

Out of range: kept within the range, one log line per vehicle (FR-012).

## R-10. Stability

**Decision**: the bar and the rebound damping enter the implicit side step as extra stiffness and
damping on the travel difference; the substep stays 1/240 s. Checked at 20 to 300 fps (FR-013).

## R-11. Performance

**Decision**: a few multiplies per axle and substep; measured before and after on the reference
articulated bus in each code PR (SC-008, +2 % at most).

## R-12. Calculator

**Decision**: per axle fields for the four entries, prefilled with the type defaults; shows roll per
g and the roll/bounce ratio from the closed form of `D-11`; writes `achse_suspension` always and the
four entries when the author changes a default (project file, outside the repository).
