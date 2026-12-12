# Quickstart: Beam axle roll

## Automated

```bash
cargo test -p omsi-vehicle --test suspension_entries      # T10-11
cargo test -p omsi-sim --test physics_beam_axle           # T10-1..T10-9
cargo test -p omsi-sim --test physics_traces              # T10-10 (Depot diff listed in the PR)
```

## In the game (maintainer, SC-009)

1. OMSI 2: a stock bus copy with the five entries on every axle loads and drives as the original.
2. A leaf bus recalculated with the calculator (type defaults): drive a roundabout at 30 km/h and
   let the wheel straighten. The body leans a few degrees, swings back once or twice, no snap.
   Ride height as before.
3. An air bus (Mi5 or MAN A23), same: it no longer leans like a boat and does not swing far past
   upright.
4. Brake to a stop from 40 km/h: the nose comes back up slower than it went down.
5. A mod without `achse_suspension`: loads, runs as air, one line in `game.log` names the file.
