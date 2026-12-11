# Parity: AI drivers and the player's indicator and high beam

Status: **implemented, checked by automated tests only; not yet compared with OMSI 2 in the
game.**

This page records observable behaviour only: what the player sees while driving. It carries no
code, addresses or internal names of any reference program. The distances and times in the
"Calibration" section are the Depot's own and are the part still to be settled in the game.

## Where the behaviour comes from

| # | Behaviour | Source | Confidence |
|---|---|---|---|
| 1 | A flash of the high beam at an AI vehicle ahead of the player on the same lane makes it move over to another lane or drive faster. | Maintainer's report of what OMSI 2 does, from playing it (2026-12-09). Not yet measured. | medium |
| 2 | A flash of the high beam at an AI vehicle that waits at a junction is taken as "go ahead": it goes on with its manoeuvre. | Same report. Not yet measured. | medium |
| 3 | AI vehicles behind the player on the lane beside make room when the player indicates a lane change. | Requested Depot behaviour. Whether and how OMSI 2 does this is **not established**. | Depot's own |
| 4 | At a junction without lights, an AI vehicle that has the right of way lets the player go when the player waits there with the indicator on. | Requested Depot behaviour. **Not established** for OMSI 2. | Depot's own |
| 5 | An AI vehicle does not start a lane change into the place where the player's moving vehicle is, or closely in front of or behind it. | Depot's own (a defect: the AI cars checked that room for each other only). | Depot's own |
| 6 | An AI vehicle that comes to a junction at speed gives way to the player where the rules give the player the right of way, braking gently. It used to do so only when it came slowly (under about 35 km/h); faster, it had decided to go before it looked at the player. | Depot's own (a defect in the right-of-way rules the Depot already had). | Depot's own |

The traffic planner is shared by OMSI Classic and Project Depot Physics (see
[../physics/classic-model.md](../physics/classic-model.md)), so all of the above is the same
in both physics modes. Rows 3 and 4 are courtesies beyond the right-of-way rules. Maintenance
decision (2026-12-09, under issue #677): they are on in both OMSI Classic and Project Depot
Physics, whatever the comparison with OMSI 2 shows for them.

## What the Depot does

### Indicator

- An indicator counts once it has been on for half a second. Read from the lamps, it stays
  "on" through the dark half of their cycle. The hazard lights ask for nothing.
- **Lane change.** The lane the player indicates towards is the lane beside the one it drives
  on, going the same way. An AI vehicle on that lane (or moving onto it) whose front is behind
  the player's middle falls back and keeps its usual following distance to the player, as if
  the player were ahead in its own lane already. It brakes at no more than 2.5 m/s² for this.
  A vehicle level with the player's front half or ahead drives on; so does one that comes up
  too fast to fall back gently, and one more than 60 m behind is not asked yet. Emergency
  vehicles and trams do not take part.
- **Junction without lights.** While the player stands or creeps (under 4 m/s) with the
  indicator on and its front within 20 m of the place where its way meets an AI vehicle's
  way, that vehicle waits at its line, if it has not entered the junction and can still stop
  gently. Where the junction's paths are marked as turns, only the turn the player indicates
  counts; otherwise every way the player may take does. At a junction with a traffic light
  on its paths or on the lanes into them the light decides, not the indicator.
- **It ends.** The AI vehicles hold back for 12 seconds in all for one indication, counted
  while one of them actually does. After that they drive on until the indicator has been
  off for a second and is switched on again.

### High beam

- A flash is the high beam lamp lit for at most 1.5 seconds and dark again. The high beam
  switched on and left on is not a flash.
- **From behind.** The nearest AI vehicle ahead on the player's lane, its rear within 60 m of
  the player's front, straight on (not round a corner), reacts unless it stands for a light,
  a junction or its stop. For 6 seconds it looks for room on a lane beside (the kerb side
  first) and moves over when it has room by the usual rules. Until it does, and for at most
  12 seconds, it drives 20 % faster than it otherwise likes to, within its own top speed.
  A timetable vehicle keeps to its route and a vehicle in its turn lane keeps that lane:
  they only drive faster.
- **At a waiting vehicle.** The AI vehicles ahead of the player within 50 m that hold back
  for the player when it flashes stop waiting for it for 8 seconds: at a junction, where
  their lane runs into the player's, behind the room they left for its lane change, and
  where they were letting the player's bus out of its stop. A vehicle that was not waiting
  for the player is not waved on. This holds only while the player
  is slower than 3 m/s, and never against the player's vehicle in or entering the place
  where the ways meet. A vehicle waved on does not make room for a lane change either. The
  flash is the local player's: the vehicles of other players in a LAN session are given way
  to as before.

## Not established (to be observed in OMSI 2)

Whether OMSI 2's AI reacts to the player's indicator at all, and how (rows 3 and 4); from how
far and at what speeds a flash is taken (row 1); whether the vehicle ahead prefers a side when
it moves over, and how much faster it drives when it cannot; for how long a flashed vehicle at
a junction keeps going (row 2); whether the headlight flasher and the high beam switch count
alike.

## Calibration (the Depot's own, to be tuned)

The numbers are in `crates/omsi-app/src/gameplay/domain/player_signals.rs`: notice time,
the 12 s of courtesy, the 60 m and 2.5 m/s² of making room, the 4 m/s and 20 m at a junction,
the 1.5 s that tell a flash from the high beam, the 60 m reach, the 6 s and 12 s after a flash
from behind and its 20 %, and the 50 m, 8 s and 3 m/s of a flash at a waiting vehicle.

## Tests

- Automated: `crates/omsi-app/tests/app/gameplay/traffic/player_signals.rs`. The rules alone
  (what a flash is, when an indicator counts and when it is used up, who makes room, the room
  a lane change needs beside the player), then scenarios stepped frame by frame on a
  synthetic two-lane road and a synthetic crossroads, each with its control run without the
  signal: room for a lane change, a vehicle beside the rear half falling back without hard
  braking, a vehicle beside the front half driving on, the end of the courtesy, no lane
  change into the player, the junction courtesy and its end, a green light overruling the
  indicator, giving way at speed to the player coming from the right, moving over after a
  flash, driving faster after a flash on a single lane and back to normal after it, going on
  a flash at a junction, and not pulling out in front of a player who flashes at speed.
- Manual, black box, in OMSI 2 and in the Depot, same map and place (a road with two lanes
  each way and a junction without lights, traffic factor high enough to have company):
  - A. Drive at 40 km/h behind an AI car on the same lane, 20 to 30 m back, on the two-lane
    road. Flash once. Note what the car does in the next 10 s (moves over, to which side;
    speeds up, to what speed; nothing). Five runs.
  - B. The same on a road with one lane each way.
  - C. Stand first at a junction without lights where an AI car waits for the player. Flash
    once. Note whether and how soon it goes. Repeat without flashing.
  - D. Drive on the left lane with an AI car 10 to 20 m behind on the right lane. Indicate
    right for 10 s without moving over. Note whether the car falls back, holds, or passes.
  - E. Wait at a junction without lights on the road that has to give way, indicator on.
    Count the AI cars with the right of way that pass before one stops, over 60 s.
