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

## In game

Maintainer's round on 2026-12-04, integration branch (build `605e53d7`: phases 2 and 3 with the review fixes). Grundorf, a two-axle city bus with `[depot_physics]`, Enhanced graphics (MSAA 8, SSAO, shadows 4096), no frame cap, random traffic up to 120, 3 min 40 s of driving. The `OMSI_PROFILE` windows (30 s each) give:

| Window | fps | ms a frame | AI vehicles near (out of range) | `player` stage, ms a frame |
|---|---|---|---|---|
| 1 | 252.6 | 4.0 | 3 (+17) | 0.58 |
| 2 | 220.9 | 4.5 | 10 (+34) | 0.64 |
| 3 | 204.6 | 4.9 | 24 (+50) | 0.68 |
| 4 | 196.7 | 5.1 | 33 (+74) | 0.66 |
| 5 | 197.7 | 5.1 | 46 (+83) | 0.67 |
| 6 | 184.0 | 5.4 | 68 (+84) | 0.67 |
| 7 | 177.3 | 5.6 | 94 (+77) | 0.67 |

Over the 223 one-second intervals: median 198 fps, 1 % low 170 fps, lowest 166 fps.

- The frame time grows with the traffic (rendering and `traffic`). The `player` stage, which holds the player's physics with its scripts, stays at 0.58 to 0.68 ms of the 4.0 to 5.6 ms frame.
- There's no `main` run on the same map, bus and route yet, so the +2 % check of SC-006 against `main` is still open (T001a, T027a, T038a). The ten loose AI vehicles weren't part of this round.

