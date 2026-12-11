# Contract: `.bus` entries of spec 010

All per axle, inside `[newachse]`, read only under Project Depot Physics. OMSI Classic ignores them.

```text
[newachse]
achse_long
-2.6
...
achse_suspension
leaf
achse_spring_track
0.97
achse_roll_centre
0.70
achse_antiroll
120
achse_rebound_share
0.75
```

## `achse_suspension` (required under Project Depot Physics)

`air`, `mixed`, `leaf`, `coil` or `leaf_coil` (any case), as spec 008. Missing: the axle runs as
`air` and the game writes one log line per vehicle naming the file and the axle (FR-018).
Unknown word: as missing.

## `achse_spring_track` (optional)

Metres between the axle's two springs (and dampers). Default by type ([research.md](../research.md)
R-5). Kept within 0.3 m and the tyre track `(achse_maxwidth + achse_minwidth)/2`.

## `achse_roll_centre` (optional)

Metres over the road at which the tyres' side forces reach the body. Default by type (R-4). Kept
within 0 and the vehicle's `[cog]` height less 0.1 m.

## `achse_antiroll` (optional)

The anti-roll bar's roll stiffness, kN·m/rad, between body and axle. Default by type as a share of
the springs' roll stiffness (R-6). 0 = no bar. Kept within 0 and 10 000.

## `achse_rebound_share` (optional)

Share of the damping that acts in rebound (extension), 0.5 to 0.95. `achse_daempfer` stays the mean
of bump and rebound. Default 0.75 (R-7).

## Out-of-range values

Kept within the range; one log line per vehicle listing every value that was kept in (FR-012).

## OMSI 2 compatibility check (phase 1, in the game)

A copy of a stock bus with all five entries on every axle loads in OMSI 2 and drives as the
unmodified copy (same method as spec 008 T005).
