# Contract: new `.bus` entries and script variable

## `[depot_design_travel]` (per vehicle, optional)

```text
[depot_design_travel]
0.10
```

- One value line: the design travel `t0` in metres for every air-sprung or mixed axle of this file.
- Without it: 0.118 m. Valid: `0 ≤ t0 < 0.24`. Otherwise: 0.118 and a log line.
- Steel axles and axles without `achse_suspension` ignore it. Classic ignores it.

## `achse_suspension` and `achse_steel_share` (per axle, optional, inside `[newachse]`)

```text
[newachse]
achse_long
-5.2
...
achse_suspension
mixed
achse_steel_share
0.4
```

- `achse_suspension`: `air`, `mixed`, `leaf`, `coil` or `leaf_coil` (any case). Without it: today's law.
- `achse_steel_share`: mixed only, 0 to 1, default 0.5.
- Classic ignores both.

## OMSI 2 compatibility check (phase 1, in the game)

A copy of a stock bus with all three entries added loads in OMSI 2 and drives as the unmodified copy
(same axle loads in the info bar, same stance). Same method as spec 004 T001.

## `Axle_DesignTravel_{a}` (script variable)

- Per axle `a` (0-based, as `Axle_Suspension_{a}_{s}`), written by the game before each script frame.
- `−t0` (metres, negative = compressed, as `Axle_Suspension`) on air and mixed axles; 0 elsewhere.
- A script's write lasts until the next frame. Undeclared in a script's varlist: nothing happens.

A levelling script holds `Axle_Suspension_{a}_{s}` at `Axle_DesignTravel_{a}` by moving
`Axle_Springfactor_{a}_{s}`.
