# Quickstart: how each phase is validated

See the [plan](plan.md) (phases), [research](research.md) (R-V, R-A) and [contracts](contracts/).

## Prerequisites

- Windows x64 with OMSI 2 installed (`OMSI_ROOT`), for the in-game checks Q1-Q4.
- `cargo test --workspace` and `scripts/physics-trace-diff.sh <base>` for every phase.

## Q1. Phase 0: OMSI 2 ignores `[depot_physics]` (#677 item a)

1. Copy a stock bus folder (for example the SD202) to a test folder; add a line `[depot_physics]`
   after `[friendlyname]` in its `.bus` file, and once more with a stray line `1` under it.
2. Start OMSI 2, put the bus on a stock map, drive one stop.
3. Expected: the bus loads, drives and stands as the unmodified copy; `logfile.txt` has no line the
   unmodified copy does not produce.
4. Repeat with openOMSI and each fork the maintainers name.

The result is written in #677 and in `contracts/bus-key.md` before phase 3.

## Q2. Phase 0: the Classic AI observations (R-A, KA-1..KA-11)

For each row of R-A, the check in its "How it is checked" column, on a stock map with the AI density
low enough to follow one vehicle. Record a short video or a screenshot sequence and fill the row with
"confirmed", "not so" and what was seen. Phase 8 does not wait for it: an unconfirmed row is implemented from the AI map as "to validate"
and corrected by a `fix/` pull request if the check differs (clarification 2026-11-09).

## Q3. Phase 0: the Mi5 levels as in OMSI 2 with #675 (#677 item d)

The Caio Millennium V articulated at rest on a flat stop, in OMSI 2 and in Depot (Classic): the three
axles' `Axle_Suspension` (Depot's vehicle info) and a side screenshot from the same camera. Expected:
9.1 / 9.8 / 9.1 cm in Depot and a level body in both.

## Q4. Later: override candidates (R-V)

The checks of R-V for V3 (coasting on a grade) and V4 (kerb), the same in OMSI 2 and in Depot. A row
whose result differs is put to the maintainer as a new override (Depot) or a `fix/` for Classic. Not
needed for this plan (D2: only the `[cog]` share for now).

## Q5. Phase 1: model documents

- Every equation has an id, inputs, outputs and the module that implements it.
- `grep -nE "0x[0-9a-fA-F]{5,}" docs/physics` is empty, and no name or threshold read from the reference executable appears (Principle VIII).
- Every Classic rule says "validated" or "to validate".

## Q6. Phase 2: conformance of today's physics

```text
cargo test -p omsi-sim --test physics_model_classic
```

Expected: every player row of [contracts/test-vehicles.md](contracts/test-vehicles.md) passes for
its vehicles in Classic. A failing row is either a defect (a `fix/` PR with that test failing before it) or a
document error (corrected in `docs/physics/`), decided in the pull request.

## Q7. Phases 3-6: nothing changes

- `scripts/physics-trace-diff.sh origin/main`: every player, AI and traffic trace identical, in both
  engines (phase 4 on); no `physics-delta` label.
- `omsi-app` settings tests: every row of [contracts/settings-cfg.md](contracts/settings-cfg.md).
- `omsi-vehicle` tests: every row of [contracts/bus-key.md](contracts/bus-key.md); a file with the key
  has no `unknown_keywords` entry for it.
- A session log shows, for each spawned vehicle, its engine and the reason.
- Frame time: the existing physics benchmark scenes before and after, within noise.

## Q8. Phase 7: Depot shares the weight about `[cog]`

- `physics_model_depot`: static sag rows (D-1) pass on every standard vehicle; the Classic rows still pass.
- Trace diff: only the `.depot` player traces change (`physics-delta`, predicted in the PR from D-1);
  every Classic trace and every AI trace identical.
- In the game: the Mi5 with `[depot_physics]` added stands nose down as before #675 (front 12.7 cm),
  without the key level as in Q3.

## Q9. Phase 8: Classic AI

- `physics_model_classic`: the AI rows of every KA-* on their vehicles.
- Trace diff: Depot AI traces identical; Classic AI traces change (`physics-delta`).
- Cost: the AI step per vehicle and frame on 40 AI vehicles, Classic against `AiBody`; Classic not
  slower (R-P). The frame time with 10 loose AI vehicles is measured and reported (there is no
  limit on loose vehicles).
- In the game: the same junction filmed in Q2, in OMSI 2 and in Depot Classic, side by side; the
  maintainer judges the body and the rear sections by eye (SC-006). The 1 cm bound on the front
  axle is the automated test on the test bends.

## Q10. Phase 9: the setting

- Launcher: the "Physics" list saves `physics=classic|depot` and reads it back.
- A session with `physics=depot`: every vehicle logs Depot; with `classic`, only the player's vehicle, if it has the key,
  log Depot.
- The menu's "Vehicle" list shows "Physics: <engine> (<reason>)" for the player's vehicle; the
  launcher's bus list marks a bus whose file has `[depot_physics]`.
- `docs/FORMATS.md`, `docs/MODDING.md` and `docs/USER_GUIDE.md` describe the key and the setting;
  `CHANGELOG.md` has the line under **Unreleased**.
