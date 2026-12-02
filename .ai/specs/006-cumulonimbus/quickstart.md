# Quickstart: validating the cumulonimbus

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

## Automated

```sh
cargo test -p omsi-content weather           # METAR CB/TCU/TS -> Cumulonimbus (SC-004)
cargo test -p omsi-app --test app weather    # placement, precip_at, flash scheduler, thunder delay (SC-008, SC-009)
cargo test -p omsi-render --test storm -- --ignored --test-threads=2   # lavapipe: SC-001, SC-002, SC-003, SC-007
cargo test -p omsi-render --test storm_bench -- --ignored --nocapture  # SC-005 numbers
```

## In game (maintainer, Windows, Enhanced unless said)

1. **Q1 (US1)**: custom weather `Cumulonimbus`, base 900 m, 16:00, sun to the side: tall cells with
   dark bases and anvils in the distance; screenshot against a reference photograph.
2. **Q2 (US2)**: wait for or place a cell over the route: the street darkens beyond a `Cumulus 3`
   shade, no sun shadows, a dark ceiling above.
3. **Q3 (US3)**: METAR with `SCT030CB` and one with `TSRA`: the type is `Cumulonimbus` in all three
   settings places.
4. **Q4 (US5)**: watch a cell for 5 minutes: flashes inside it and bolts to the ground; thunder
   after about 3 s per km; muffled in the cab.
5. **Q5 (US6)**: drive into a rain shaft and out again: rain, glass drops and rain sound start and
   stop with it; the road gets wet and dries afterwards.
6. **Q6 (SC-005)**: in-game fps counter, 60 s on the same route with `Cumulus 3` and with
   `Cumulonimbus` cells in view: at most +5 % frame time; again with the storm setting off: as
   `Overcast 1`.
7. **Q7 (FR-011)**: Vanilla+ and DX9 with `Cumulonimbus`: `Overcast 1` sky, flashes on the scene,
   thunder, local rain.
