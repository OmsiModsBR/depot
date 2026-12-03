# Contract: the `D-8` rule in `docs/physics/depot-model.md`

The feature has no new file keys and no new script variables (clarifications Q2 and Q5). Its public
contract is the model document, which the tests check the code against (spec 002, FR-014 of this
spec).

## New section `D-8. Tyre forces from slip (Dugoff)`

Fields, in the document's usual form:

- **Inputs**: each tyre's load `F_z` (its strut force, capped at `achse_maxforce`), its slip angle and
  longitudinal slip, the surface grip `μ` of `C-5`, the wheel's spin and `achse_inertia_inv`, the
  body's forward speed, the axle's `achse_maxwidth` and `achse_minwidth` (twin tyres) and whether it
  follows the steering wheel (steering compliance).
- **Outputs**: each tyre's force along and across, at its contact point; the wheel's spin.
- **Module**: `physics/implementation/depot/tyre.rs`, through the Engine rules in
  `physics/implementation/engine.rs`.
- **Basis**: *physics* for the Dugoff law, the relaxation and the measured defaults; *tuned* for
  `v_c`, `k_μ`, `STEER_COMPLIANCE` and the handover band.
- **Status**: checked by unit tests against the closed-form law; no claim is made about OMSI 2.
  Classic keeps `C-4`, `C-5` and `C-7`.

Body: the equations of research R-2, R-3, R-5 and R-6 (LaTeX-free `text` blocks, as the other
`D-*` sections), the defaults table of [data-model.md](../data-model.md), and a "What it means" paragraph
(rear swinging out in a quick swerve, locked wheels losing the steering, a lifted wheel losing only
its own grip, understeer in ordinary bends).

## Changes to existing sections

| Section | Change |
| --- | --- |
| Overview table and intro of `depot-model.md` | add `D-8`; "eight overrides" |
| `D-3` | "applies while the body is under 3 m/s (the handover band of `D-8`)" |
| `D-7` | "applies while the body is under 3 m/s; above, the tyre's slip angle gives the scrub (`D-8`)" |
| `common-model.md` `C-7` | one line: "Under Project Depot Physics, above 3 m/s, see `D-8`" |
| `common-model.md` `C-4` | one line on the wheel's spin under `D-8` |

Public text follows Principle VIII: sources by title (NHTSA report, published tyre measurements),
no reference-executable details.
