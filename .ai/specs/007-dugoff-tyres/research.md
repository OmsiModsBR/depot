# Research: Dugoff tyre model in Project Depot Physics

Phase 0 of [plan.md](plan.md). Each item: Decision, Rationale, Alternatives considered. Code read at
`9d78184` (branch `docs/dugoff-tyre-spec`, on `main` at `60c9de2` and later).

## R-1. Today's tyre pipeline and where the model goes

**Decision**: keep the substep pipeline of `train.rs` (`steer_to`, `prepare`, `lateral_start`,
`lateral_pass` x `PASSES`, `lateral_end`, `integrate`, `end_substep`, at `SUBSTEP_DT` = 1/240 s) and
add the tyre model as an Engine rule (`implementation/engine.rs`) that `prepare` calls for the forces
along the tyre and `lateral_start` / `lateral_end` call for the forces across it. OMSI Classic's
branch of each rule is today's code, moved unchanged.

**Rationale**: the pipeline already separates along (`prepare`: standing, rolling and slipping
tyres, `advance_spin`) and across (`lateral_*`: the hold as impulses capped at `μ · grip · h` per
pass, the holding state of `C-7`, `D-3`). Engine rules are the established place for differences
(PR #798, `engine.rs`); one dispatch point per phase keeps Classic bit-identical (SC-005).

**Alternatives considered**: a second, Depot-only substep pipeline (duplicates suspension, joints and
integration, against Principle X); replacing the impulse solver for both engines (breaks Classic).

## R-2. Dugoff force law and its calibration to the surface grip

**Decision**: per tyre, with load `F_z` (the strut force, capped at `achse_maxforce` as `grip` is
today), longitudinal slip `κ`, lagged slip angle `α'` (R-3), cornering stiffness `C_α` and
longitudinal stiffness `C_s` (R-4):

```text
λ   = μ_D · F_z · (1 − |κ|) / (2 · sqrt(C_s² κ² + C_α² tan² α'))
f   = λ (2 − λ) if λ < 1, else 1
F_x = C_s · κ / (1 − |κ|) · f          F_y = − C_α · tan α' / (1 − |κ|) · f
```

with the friction falling with the sliding speed `v_s = |v| · sqrt(κ² + tan² α')`:

```text
μ_D = k_μ · μ_surface · (ρ + (1 − ρ) · exp(−v_s / v_c))
```

`μ_surface` is the per-wheel value of `C-5` (`surface_grip`), unchanged. Defaults: `ρ = 0.9`
(sliding over static grip; 0.72 / 0.80 measured on a large tyre, Babulal, Stallmann and Els), `v_c =
3 m/s` (tuned), and `k_μ` chosen once, in the first implementation phase, so that the largest force
the law reaches at the test coach's reference load equals `μ_surface · F_z` (FR-003; about 1.08 for
pure cornering, the exact value fixed by a unit test that maximises the law numerically).

**Rationale**: Dugoff gives combined slip in one closed formula (spec Assumptions); `κ` and `α` share
one force budget, so a locked wheel (`κ = −1`) passes no side force (US2). The pure Dugoff law only
approaches `μ F_z` and has no peak; the sliding-speed fall-off gives the drop beyond the peak that
FR-004 asks for, and `k_μ` restores the surface table's limit.

**Alternatives considered**: the original Dugoff `ε` reduction `μ (1 − ε v_s)` (goes negative at
high sliding speed, needs a floor anyway); a friction ellipse over the brush model (two models to
tune instead of one); TMeasy (needs per-tyre fitted data no mod has).

## R-3. Relaxation

**Decision**: lag the slip angle, not the force: each tyre keeps a lateral deflection state
`α'` that follows `dα'/dt = (|v_x| · (α_kin − α'))/σ` with `α_kin = atan(v_y / max(|v_x|, v_min))`,
integrated with the exact exponential over the substep (`α' += (α_kin − α') · (1 − exp(−|v_x| h /
σ))`). `σ = 1.2 m` (measured 1.22 to 1.57 m on a large tyre); no lag along the tyre (the wheel's spin,
R-5, is already a lag there).

**Rationale**: lagging the slip keeps the saturation of R-2 exact at every instant and is the usual
first-order form (Pacejka); the exponential update is unconditionally stable at any speed and step.
It replaces `D-3`'s `RELAXATION_LENGTH` (0.6 m) lag of the yaw acceleration above the handover band.

**Alternatives considered**: lagging the force (the lagged force can exceed the new limit after a
load change); no relaxation (Luty 2015: relaxation amplifies yaw and lateral acceleration in the
0 to 2.5 Hz band that a double lane change excites, which is the effect US1 needs).

## R-4. Default stiffnesses (FR-010)

**Decision** (revised 2026-12-03, spec clarification after the analysis): per tyre with load `F_t`,

```text
C_α(F_t) = (a − b · min(F_t, F_max)) · min(F_t, F_max)      a = 15.8 /rad, b = 1.74e-4 /(N rad)
F_max    = a / (2 b) ≈ 45.5 kN                               (C_α constant above it)
```

fitted through the two published points of a 16.00R20 tyre (4743 N/degree at 23 kN, 6101 N/degree
at 53 kN). Each axle side (one `RigidWheel`) counts as `n = 2` tyres when its contact band
`(achse_maxwidth − achse_minwidth) / 2` is wider than `TWIN_WIDTH` = 0.40 m (a single 385 mm tyre is
narrower), else `n = 1`; the side's stiffness is `n · C_α(F_z / n)`. Every axle whose angle follows
the steering wheel (the front axles of `C-6`; a `D-5` axle steered by the driver) multiplies its
`C_α` by `STEER_COMPLIANCE` = 0.8. Along the tyre, `C_s = c_s · F_z` with `c_s = 12`.

**Rationale**: with `C_α ∝ F_z` on every tyre, the Dugoff `λ` and `F_y / F_z` do not depend on the
load, so every axle needs the same slip angle for the same lateral acceleration: the bus steers
exactly neutral until the limit, which contradicts Q1 (found by `/speckit-analyze`). The three
sources above are the measured physical ones and need no `.bus` key (Q2). Linear understeer
gradient `K = F_f / C_f − F_r / C_r` on V6 (33 % of the weight on the front axle, twin rear tyres):
load sensitivity and twins alone give −0.03 °/g (neutral); with `STEER_COMPLIANCE` 0.8, +1.2 °/g;
the same coach with 40 % on the front axle, +1.8 °/g; real coaches lie around 1 to 3 °/g. Single
rear tyres give about −2.5 °/g without compliance, so a bus whose `.bus` widths say single rear
tyres oversteers as its numbers imply (Principle III). `STEER_COMPLIANCE` is *tuned* (heavy-vehicle
steering systems lower the front axle's effective stiffness by 15 to 30 %); `c_s` is a common
textbook ratio for truck tyres (to be confirmed against the braking scenario of US2, where it sets
how fast a wheel locks).

**Alternatives considered**: `C_α = 8 · F_z` on every tyre (neutral steer, above); a per-axle `.bus`
key for twin tyres or stiffness (ruled out by Q2); steering compliance alone (understeer then does
not depend on how the bus is loaded); accepting neutral steer (rejected by the maintainer).

## R-5. The wheel's spin above the handover band

**Decision**: above 1 m/s every wheel on the ground integrates its spin from the drive torque, the
brake torque (Coulomb, never reversing the wheel), and the tyre's force along `F_x(κ)`, with the
axle's `achse_inertia_inv` (0.002 when absent); `κ = (ω r − v_x) / max(|v_x|, v_min)`. The update is
semi-implicit in `F_x` (the slope `∂F_x/∂ω` linearised at the start of the substep) so a light wheel
stays stable at 240 Hz. The scripts read the spin as today (`Wheel_RotationSpeed_*`). Below 1 m/s,
`advance_spin`'s gripping / slipping / locked states stay as they are.

**Rationale**: script ABS (US2) compares the wheel's speed with the road's; it needs a wheel that
slows below the road speed under a brake and recovers when the brake opens. Today's `advance_spin`
switches gripping to slipping at `SLIP_MARGIN`; a continuous slip replaces that switch above the band.
Stability: with `C_s = 12 · 23 kN`, `r = 0.52 m`, `I = 500 kg m²` and `v = 1 m/s`, the explicit factor
`C_s r² h / (I v)` is about 0.6, under 2; the semi-implicit step covers lighter wheels a mod may
declare.

**Alternatives considered**: keeping the gripping/slipping switch and only removing side grip from a
slipping wheel (no gradual lock, the ABS would cycle between two states only).

## R-6. The handover band and the blend (FR-008)

**Decision**: `w = clamp((|v_x,body| − 1) / 2, 0, 1)` per body; along and across, the force each tyre
passes is `w · F_dugoff + (1 − w) · F_today`, where `F_today` is the impulse today's rules would
apply over the substep (divided by `h`). With `w = 0` the code path is today's exactly; with `w = 1`
today's rules are not evaluated. The holding state of `C-7` and `D-3`'s check run only while `w < 1`.

**Rationale**: the explicit lateral damping `C_α / v` of a tyre is stable at 1 m/s (`C_α h / (m_wheel
v)` ≈ 0.22 for the test coach), and the static hold of the standing tyres keeps a parked bus from
creeping (US4). A linear blend over 2 m/s is short enough to keep the low-speed scenarios (full lock
at 5 km/h is `w` ≈ 0.19) close to today's.

**Alternatives considered**: a hard switch at 3 m/s (a step in force; rejected by Q4); a low-speed
damping term instead of the blend (still creeps on a slope: no static friction).

## R-7. Roll and the lifted wheel (FR-007, FR-012)

**Decision**: above the band the tyre forces act at the contact point `c.r` with their full arm (no
`rn.y = 0`), and the bend's-pull roll torque `m · cog.z · v · ω_z` of the holding state is not
applied; in the band both scale with `w` and `1 − w`. A wheel with no load passes no force and does
not change the others' state (there is no shared holding flag above the band).

**Rationale**: the holding state zeroed the tyres' roll arm because a hold taken at the ground
"kicked the body over" with every steering change (comment in `lateral_start`); with forces from slip
angles and the lag of R-3 the force builds smoothly, so the arm is the physical one. The airborne
rule of `C-7` ("a wheel in the air drops the holding state") stays below the band only.

## R-8. Steerable axles and joints

**Decision**: above the band `D-7`'s reach (`hold_reach`, `SCRUB_FULL_ANGLE`) and the line hold
`LineHold` are not used: a tyre that does not point at the centre of the turn has a slip angle and
passes the Dugoff force for it. `D-5` (turning line) and `D-6` (modes) keep deciding the angles. Joints
keep their constraint (`JOINT_PASSES`), unchanged.

**Rationale**: scrub is exactly a tyre at a slip angle; keeping the reach rule above the band would
count it twice. The turning line of `D-5` still matters for the angles the axles point at.

## R-9. Where the state lives (Principle X, PR #798 findings)

**Decision**: the per-tyre lagged slip angle lives in `EngineState::Depot` (beside the yaw state of
`D-3`), indexed like `RigidBody::wheels`; the wheel's spin stays on `RigidWheel` (both engines read
it). Pure functions for the force law, the friction law and the slip in a new module
`implementation/depot/tyre.rs`; the blend in the Engine rules.

**Rationale**: engine-only state on the common body was a finding of the separation review; the pure
law is unit-testable from `tests/` through the `testing` module.

## R-10. Validation vehicles and scenarios

**Decision**: a synthetic two-axle coach V6 in `crates/omsi-sim/tests/support` (13 m, 14 t, cog
height 1.64 m, springs 215 / 416 kN/m, track as `achse_maxwidth` 2.30 / 2.42 m, lock radius 9.1 m:
the round values of a typical highway coach, made for the test); scenarios: double lane change 60
km/h (US1), braked bend 50 km/h with and without a test ABS (US2), ramp steer at rising entry speeds
(US3), steady bends at 0.1 to 0.4 g against the closed-form steady state of the same law (SC-004),
parking on 8 % and full lock at 5 km/h (US4). Classic traces: `scripts/physics-trace-diff.sh` must
report all identical.

**Rationale**: no OMSI content in the repository (Principle VIII); the values only need to be
plausible. NHTSA DOT HS 811 633 gives the wheel-lift band for US3 (56 to 63 km/h for three
motorcoaches without stability control).

## R-11. Performance (SC-006, Principle VII)

**Decision**: the game has no physics timing log, so phase 2 adds a `--bench` option to
`crates/omsi-sim/examples/handling.rs`: it runs V6-like bodies (the player's coach plus 10 loose
bodies) for 60 simulated seconds of the T7-2 manoeuvre and prints the wall time per physics step
(median and 99th percentile). Each pull request that changes the physics step (phases 2 and 3)
reports it before and after, on the same machine, together with the game's frame rate and 1 % low
(`show_fps`) on the same map, bus and route; budget +2 % of frame time. Cost per tyre per substep: one `sqrt`, one `exp` (friction) and one `exp` (relaxation),
about 40 flops; 4 tyres x 4 substeps x 60 fps.

**Rationale**: the PGS passes for the lateral hold (8 per substep) are not evaluated above the band,
which should offset most of the new cost.

## R-12. Sources

- Hirschberg, Rill, Weinfurter, *User-Appropriate Tyre-Modelling for Vehicle Dynamics in Standard
  and Limit Situations* (TMeasy), Vehicle System Dynamics 38(2), 2002.
- Babulal, Stallmann, Els, *Parameterisation and Modelling of Large Off-Road Tyres for Handling
  Analyses*, University of Pretoria.
- Luty, *Influence of the Tire Relaxation on the Simulation Results of the Vehicle Lateral
  Dynamics*, Journal of KONES 22(1), 2015.
- Elsasser, Barickman et al., *Test Track Lateral Stability Performance of Motorcoaches Equipped With
  Electronic Stability Control Systems*, NHTSA DOT HS 811 633, 2013.
- Dugoff, Fancher, Segel, *An Analysis of Tire Traction Properties and Their Influence on Vehicle
  Dynamic Performance*, 1970 (equations in their textbook form); Pacejka, *Tire and Vehicle
  Dynamics*, for relaxation.
