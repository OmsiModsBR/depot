# Quickstart: validating the Dugoff tyre model

## Automated (every phase)

```sh
cargo test -p omsi-sim --test physics_model_depot     # D-8 closed forms, T7-1..T7-11
cargo test -p omsi-sim --test physics_traces          # traces still deterministic
scripts/physics-trace-diff.sh origin/main             # Classic traces must be identical (SC-005)
cargo test --workspace && cargo build --release
```

Expected: every Classic trace identical; Depot traces differ only in the scenarios listed in the pull
request's predicted delta (label `physics-delta`).

## Performance (SC-006)

In each pull request that changes the physics step (phases 2 and 3), same machine, before and after:

```sh
cargo run --release -p omsi-sim --example handling -- --bench   # physics step: median, p99
```

and in game, same map, bus and route, a 2-minute drive with `show_fps` on, then the same after
pushing 10 AI vehicles loose: compare the frame rate and 1 % low. Pass: frame time +2 % at most.

## In game (SC-007, maintainer)

Bus: a two-axle highway coach with `[depot_physics]`, a steering wheel (the mouse limits the lock at
speed by design), `red_steer_spd` off.

1. **Q1** Double lane change at 50 to 60 km/h on a wide dry road: the yaw lags the steering and,
   past the grip, the bus runs wide (a high coach lifts an inner wheel first). With phase 3, braking
   or the retarder in the swerve swings the rear out.
2. **Q2** Brake fully in a 50 km/h bend on a bus whose scripts have no ABS: the bus slides wide.
3. **Q3** Same on a bus with script ABS (for example a `bremse_*.osc` that compares
   `Wheel_RotationSpeed_*` with `Velocity_Ground`): the bus keeps the bend.
4. **Q4** Park on a steep slope, wait a minute: no creeping, no trembling.
5. **Q5** Ordinary driving: bends feel slightly more understeering than before, with no jolt when
   moving off or stopping.
