# Quickstart: validating sky light inside vehicles in Enhanced

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

## Automated (CI, lavapipe)

```sh
cargo test -p omsi-render --test vehicle_sky_bake     # CPU bake (research R-1..R-6)
cargo test -p omsi-render --test vehicle_sky_render   # GPU, Enhanced (SC-001, SC-003)
cargo test -p omsi-render --test render_modes         # Vanilla+ unchanged (SC-007)
```

Expected:

- `vehicle_sky_bake` on a synthetic "box bus" (closed shell 12 × 2.5 × 3 m, side window band of
  glass with transmission 0.8, seat blocks):
  - a cell in the middle at seat height sees `v` between 0.1 and 0.35, bent towards the windows;
  - a cell under a seat sees less than a cell above it;
  - with the glass made opaque the inside cells see 0 (only the joint/opening rules can open it);
  - with the roof removed the cells see the sky from above (`v` above 0.45);
  - a cell outside the shell 0.4 m from a side sees `v` above 0.45 (outer paint unchanged);
  - an articulated pair: rays through the coupling face are blocked (R-5);
  - side windows at 20 % and a windscreen at 90 %: saloon cells see at most half of what they see
    with 80 % side windows, and the driver's cells see more than the saloon's (FR-015);
  - a pane whose texture alpha runs from clear to dark lets through more at its clear end;
  - a broken input (NaN vertex, empty mesh) returns an error, no panic.
- `vehicle_sky_render`: one frame of the box bus with a mid-grey floor inside and a mid-grey
  ground outside:
  - overcast, noon: inside floor luminance / outside ground luminance between 0.05 and 0.25
    (SC-001);
  - clear sky, sun through the windows: a sunlit floor patch within ±3 % of the same scene with the
    volume disabled (SC-003); the outer roof within ±3 % (SC-003);
  - the shaded floor under the clear sky is brighter than the same floor under the overcast sky
    (SC-004).
- `render_modes`: Vanilla+ picture identical to the reference (SC-007).

## In game (maintainer, Windows)

1. Build the PR, set Enhanced, shadows on.
2. **Q1 (US1, SC-001, SC-009)** [done 2026-12-09]: Desafio, NEOMAN V3 (or MAN A23), 12:00, weather `Overcast`,
   saloon lights off. Screenshot from the driver's seat towards the saloon and one from the middle of
   the saloon. The saloon is clearly darker than the street through the windows; compare with a
   photograph of a real bus on an overcast day.
3. **Q2 (SC-002)** [done 2026-12-09]: same view, switch the saloon lights on: the saloon gets visibly brighter.
4. **Q3 (US1 sc. 3-4, SC-003, SC-004)** [done 2026-12-09]: same place, clear sky, 10:00 with the sun through the side
   windows: sun patches as before; shaded saloon darker than before but not black; seats near the
   windows brighter than the middle.
5. **Q4 (US1 sc. 5)** [done 2026-12-09]: outside view of the bus, both weathers: paint and windows as before; wheel
   arches darker.
6. **Q5 (US1 sc. 6)**: an articulated bus (Mi5 UA E5): look along the saloon through the joint: no
   bright band at the bellows.
7. **Q6 (SC-005, SC-006)** [done 2026-12-09]: start-up time to drive with the player bus (log line of the load) and
   fps, uncapped, at the reference spot (Desafio, NEOMAN V3 cab, 12:00), before and after.
8. **Q7 (US2, P2)**: stand next to an AI bus of the same type: its inside matches the player's.
   Watch the first minutes of traffic: no stall when new types appear.
9. **Q8 (US3, P4, SC-008)**: overcast, a bus shelter: the pavement under the roof is darker than the
   open pavement, with a soft edge; clear sky: the shelter's sun shadow as before. Fps before/after.
10. **Q10 (FR-015, SC-010)**: a bus with tinted side windows and a clear windscreen (or the
    maintainer's darkest-tinted model), overcast noon: the saloon is darker than in a bus with
    clear side windows, the driver's area brighter than the saloon.
11. **Q11 (FR-014)** [done 2026-12-09]: start the same session twice: the second start reads the cache (log line),
    load time to drive no longer than today's.
12. **Q9** [done 2026-12-09]: switch to Vanilla+ and Vanilla: nothing changed.
