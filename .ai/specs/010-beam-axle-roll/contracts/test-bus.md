# Contract: test vehicles and checks of spec 010

Vehicles: V1 of `tests/support/vehicles.rs` with calculator springs (`v1_tuned`), physical inertia
`[130, 13, 128]` t·m², as `leaf` 1.8 Hz ζ 0.35, `air` 1.15 Hz ζ 0.30, `mixed` 1.6 Hz ζ 0.30; V3/V5
for articulated runs. Manoeuvre: 10 m/s, steering 0.25 for 9 s (about 2.8 m/s²), then 0.

| Id | Check | Spec |
| --- | --- | --- |
| T10-1 | with `t_s = t_t`, no bar, `h_rc = 0`, `r = 0.5`: frame for frame equal to `D-10` with the damper limit kept | R-3 |
| T10-2 | rest pose of each type with default entries = without `D-11` (5 mm, 0.05°) | FR-008, SC-004 |
| T10-3 | steady roll per g within 3 to 8°/g, each type | SC-002 |
| T10-4 | let go: overshoot ≤ 20 % of the steady roll, under 0.1° within 3 s | SC-003 |
| T10-5 | free roll (kick) frequency 0.6 to 0.9 × bounce frequency, each type | SC-003, R-2 |
| T10-6 | rebound share 0.75: rise after a 2.5 m/s² stop slower than the fall, ratio within 10 % of the closed form | SC-005 |
| T10-7 | inner wheel lift at the beam axle's closed-form lateral acceleration within 5 % | SC-006, FR-009 |
| T10-8 | out-of-range entries kept in, one log line; axle without `achse_suspension` runs as `air` with one log line | FR-012, FR-018 |
| T10-9 | 20 to 300 fps, pauses and 0.5 s spikes: no growing motion | FR-013 |
| T10-10 | Classic traces identical; Depot trace diff listed with reasons | SC-001 |
| T10-11 | entries parsed (each, any case, missing, bad number) | FR-002..FR-005 |
