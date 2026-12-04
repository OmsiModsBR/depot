# Spec 007 timing (SC-006)

Time per frame of physics from `cargo run --release -p omsi-sim --example handling -- <bus> --bench`. The bench runs V6 as a `.bus` file (one with `[depot_physics]`, one without) and ten loose copies, through 60 s of the T7-2 double lane change. Times are in µs. The same bench file was run on every commit. Medians are from two or three runs.

| Commit | Depot median | Depot p99 | Classic median | Classic p99 |
|---|---|---|---|---|
| `main` before spec 007 (T001a) | 149 | 250-300 | 143-146 | 225-280 |
| Phase 2, forces across (#925, T027a) | 111-115 | 170-270 | 138-153 | 180-265 |
| Phase 3, spin and forces along (#930, T038a) | 129-131 | 190-260 | 149-152 | 180-280 |

- **Phase 2:** above 3 m/s, Depot skips the lateral passes of `C-7` and `D-3`.
- **Phase 3:** each wheel's spin step evaluates the tyre law three times: the force, its slope in `ω`, and the final force.
- **Classic:** the code is unchanged across all three commits, so its spread is the machine's noise.

The in-game check is still owed by the maintainer: frame rate and 1 % low with `show_fps`, on the same map, bus and route, before and after (T001a, T027a, T038a).
