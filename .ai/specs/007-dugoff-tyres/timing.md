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

The same round on `main` (build `bf1bd824`, the commit the integration branch starts from), same map, bus, settings and traffic, 2 min 47 s of driving. The first window (455.6 fps, 2.2 ms, `player` 0.25 ms) covers the start before the bus moves and is left out:

| Window | fps | ms a frame | AI vehicles near (out of range) | `player` stage, ms a frame |
|---|---|---|---|---|
| 2 | 219.5 | 4.6 | 9 (+33) | 0.59 |
| 3 | 197.9 | 5.1 | 14 (+54) | 0.71 |
| 4 | 187.0 | 5.3 | 26 (+71) | 0.72 |
| 5 | 184.9 | 5.4 | 37 (+84) | 0.70 |

Over the 167 one-second intervals: median 194 fps, 1 % low 164 fps, lowest 160 fps.

- **Result (SC-006):** at the same traffic, the integration branch's frame time is the same as `main`'s or lower. With 9 to 10 AI vehicles near, it's 4.5 ms against 4.6 ms. With 33 to 37, it's 5.1 ms against 5.4 ms. The `player` stage is 0.58 to 0.68 ms against 0.59 to 0.72 ms. The median (198 against 194 fps) and the 1 % low (170 against 164 fps) are higher, even though the branch's round ended with more traffic. This is within the +2 % limit, in line with `handling --bench` (Depot 149 µs on `main`, 129 to 131 µs after phase 3).
- The rounds compare `main` with phases 2 and 3 together. No in-game round was run between the phases. The ten loose AI vehicles weren't part of either round.

