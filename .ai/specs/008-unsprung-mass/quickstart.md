# Quickstart: validating spec 008

## Automated

```sh
cargo test -p omsi-vehicle --test suspension_entries      # T8-15
cargo test -p omsi-sim --test physics_model_depot         # T8-1..T8-13, T8-16
scripts/physics-trace-diff.sh                             # T8-14, Classic identical
cargo run -p omsi-sim --example handling --release -- --bench   # SC-009 (the --bench flag comes with spec 007 phase 2)
```

In this container the `omsi-sim` tests need the ALSA stub (see the thread notes); on Windows they run
as is.

## In the game (maintainer)

1. **OMSI 2 check** (phase 1): add `[depot_design_travel]`, `achse_suspension`, `achse_steel_share`
   to a copy of a stock bus; OMSI 2 loads and drives it as before ([contracts/bus-entries.md](contracts/bus-entries.md)).
2. **Air bus stands at its height**: Mi5 recalculated at 1.15 Hz with `achse_suspension air` on every
   axle, Depot physics: front and rear stand level at the old OMSI look; the ECAS kneel lowers the door
   side about 8 cm and returns.
3. **Design travel**: same bus with `[depot_design_travel]` 0.08: it stands about 4 cm higher.
4. **Ride** (SC-010): speed table at 30 km/h, a kerb, a braking stop: the wheels move in their arches,
   the body no longer feels too firm.
5. **Classic**: the same bus under OMSI Classic behaves exactly as before.

## Results

**Timing** (`handling --bench`: a Depot bus like V1 plus ten loose copies, 60 simulated seconds,
wall time per physics step in µs, median / 99th percentile over several runs, which are noisy):

| Build | Median | p99 |
|---|---|---|
| Before phase 3 (T001) | 110–116 | 137–234 |
| After phase 3 (T034a) | 111–123 | 156–248 |
| After phase 4, no entries (T045) | 117–128 | 214–287 |
| After phase 4, `air` on every axle | 117–122 | 171–272 |
| After phase 4, `leaf` on every axle | 122–123 | 175–220 |

No change stands out of the run-to-run noise (SC-009).

**In the game** (T047): the maintainer tried items 2 to 5 with the buses recalculated in the
calculator and reported no problem. Item 1 (T005, OMSI 2 reads a file with the new entries as
before) has not been reported yet.

**Calculator** (T046): the physics calculator now gives each axle its unsprung mass and
tyre hop, sets the spring from the two-stage frequency, and writes `achse_suspension`,
`achse_steel_share` and `[depot_design_travel]`.
