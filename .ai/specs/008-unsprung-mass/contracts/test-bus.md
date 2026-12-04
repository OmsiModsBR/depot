# Contract: test vehicles and scenarios (spec 008)

## Vehicles (in `crates/omsi-sim/tests/support/vehicles.rs`)

V1 (12 m solo 4x2) carries the scenarios, in four variants built by one helper that adds entries
to its axles: no entry (V1), `air` both axles (V1-air), `leaf` both axles (V1-leaf), `mixed` 0.5
both axles (V1-mixed), each with calculator springs at 1.15 Hz (air) or 1.8 Hz (leaf). V5 and V9
cover articulated and light vehicles.

## Scenarios (`tests/physics_model_depot.rs`, `tests/physics_traces.rs`)

| Id | Scenario | Pass | Spec |
| --- | --- | --- | --- |
| T8-1 | V1, 5 cm step at 30 km/h, up and down | axle hop 8–15 Hz, decays to 1/10 in 0.5 s; body peak accel below today's | SC-002, SC-003 |
| T8-2 | V1, pitch and roll kick at rest | within 10 % of the two-stage closed form; bounce 1.0–1.5 Hz | SC-002 |
| T8-3 | V1 and V5, rest on level road, no entry | within 5 mm and 0.05° of today's pose | SC-004 |
| T8-4 | V1, 50 km/h flat after each scenario | body and axles below 1 mm within 3 s | SC-005 |
| T8-5 | V1, 2.5 m/s² stop and 0.3 g bend | no tyre load 0; stop and bend end within 2 % of today | SC-006 |
| T8-6 | V1, 15 cm kerb at walking pace and head-on | climbed; head-on is a wall; axle rolls more than body | SC-007, US3 |
| T8-7 | V1, V5, V9 at 20–300 fps, 0.5 s spikes, pauses | no growth, no wheel below road | SC-008 |
| T8-8 | V1-air, sf 1, springs 0.9–1.8 Hz | every strut at 0.118 ± 0.005 m | SC-011 |
| T8-9 | V1-air, sf 0.55 then 1; then +3 t | drop 0.45·P0/k ± 5 %, back to 0.118; with +3 t sinks ΔW/k, engine does not lift | SC-012 |
| T8-10 | V1-leaf, small and large sine inputs | small: < 1 mm; large: loop width 2·F_c ± 10 % | SC-013 |
| T8-11 | V1 with and without entries absent | identical traces | SC-014 |
| T8-12 | V1-air with `[depot_design_travel]` 0.08 and 0.15 | struts at that travel ± 5 mm | SC-015 |
| T8-13 | V1-mixed, sf 1, then sf 0.55 | stands at t0; drop only from the air part | FR-023 |
| T8-14 | Classic, every existing scenario | bit-identical (`scripts/physics-trace-diff.sh`) | SC-001 |
| T8-15 | parser: invalid entries | fallback + one log line each, no panic | Principle IV |
| T8-16 | `Axle_DesignTravel_{a}` | −t0 on air/mixed, 0 otherwise, rewritten each frame | FR-025 |
