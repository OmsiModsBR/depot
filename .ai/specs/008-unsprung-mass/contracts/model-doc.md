# Contract: the `D-10` rule in `docs/physics/depot-model.md`

## New section `D-10. Unsprung axles, tyre springs and suspension types`

- **Inputs**: `[mass]`, `[momentofintertia]`, `[cog]`; per axle `achse_feder`, `achse_daempfer`,
  `achse_maxforce`, `achse_maxwidth`, `achse_minwidth`, `achse_antrieb`, steering (front or spec 004),
  `achse_suspension`, `achse_steel_share`; `[depot_design_travel]`; per side `Axle_Springfactor`;
  `D-1` empty rest loads.
- **Outputs**: per side the strut travel and the tyre load (to `C-4`, `C-5`, `C-7`, `D-3`, `D-8`);
  `Axle_Suspension`, `Axle_DesignTravel`; the body's forces.
- **Module**: `physics/implementation/depot/suspension.rs`, through `Engine` rules in `engine.rs`.
- **Basis**: *physics* for the two-stage model, the tyre stiffness and the air law; *estimated* for the
  unsprung masses, tyre damping, leaf friction and `β`, the mixed default share; *reference look* for
  0.118 m.
- **Status**: unit tests against closed forms (contracts/test-bus.md); no claim about OMSI 2.

Body: the force chain and equations of research R-2, R-7 to R-10 and R-13 in `text` blocks; the
constants table of [data-model.md](../data-model.md); "What it means": the wheels move against the
body, an air bus stands at its design height and its scripts level and kneel it, a leaf bus sinks
with its load and feels stiff over small bumps.

## Changes to existing sections

| Section | Change |
| --- | --- |
| `C-3` (common-model.md) | note: under Project Depot Physics the lower end (strut on the ground) is replaced by `D-10` |
| `D-1` | its loads are also each air side's nominal load `P0` (less the axle's weight) |
| `D-2` | the payload adds to the sprung body; the axles do not change |
| Index | `D-10` row |
