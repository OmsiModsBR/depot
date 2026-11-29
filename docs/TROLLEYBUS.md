# Trolleybuses

Project Depot runs trolleybuses on its own: poles, overhead wire, switches, crossings, wire
sounds and sparks. No plugin is needed. That matters because the 64-bit engine cannot load the
32-bit trolleybus plugins of OMSI 2.

Depot does not bring the trolleybus content, though. It reads the content of the existing
plugin-based convention, from the player's OMSI 2 folder: the same parameter file, vehicle
registry, wire splines, switch objects and recordings the plugin used. None of these files ship
with Depot, because nothing from an OMSI 2 installation goes into the project. Installing them is
up to the player, as for any map or bus.

There is no setting to turn it off: a map without wire has no wire, and a bus without poles runs as an ordinary bus. A map can come in two versions, one `global.cfg` with the wire and one without.

## What goes where

| File or folder | Where Depot looks for it | What it holds |
|---|---|---|
| `TrolleyWirePlugin.cfg` | first Depot's content folder `Plugins\`, then the OMSI 2 folder `Plugins\` | where the wire hangs, how the poles move, when they leave the wire, sounds and sparks |
| `TrolleyWireVehicles.ini` | the same | which buses are trolleybuses, and where their poles stand |
| `Sounds\AckerTroll\` | the OMSI 2 folder (and Depot's content folder) | the recordings of switches, crossings and sparks |
| wire splines and switch objects | the map, as usual | the overhead wire itself |

Both `Plugins\` files are needed. If either one is missing, there are no trolleybuses in that
session, and the log says so once.

Depot's content folder comes first, so you can tune a copy of the two files there without
touching your OMSI 2 folder. The plugin DLLs (`TrolleyWirePlugin.dll` and its companions) are not
read. You can leave them, since OMSI 2 still uses them, but Depot does not need them.

## Making a bus a trolleybus

A bus is a trolleybus when its model has working poles: meshes that the convention's pole
variables animate (`shtanga_lev_rot`, `shtanga_prav_rot` and the shoes' `shtanga_lev_shoe_rot`,
`shtanga_prav_shoe_rot`; the scripts' `_v` copies count too). Depot looks for them as the bus is
placed, in every part of it; the part that has them carries the poles. Each pole stands where
the model draws it: its foot at the pivot of its turn, its shoe where the wire meets the shoe
(see below). Nothing has to be declared, so a vehicle folder can be renamed or copied freely.

This is Depot's own: OMSI 2's plugin knows a trolleybus only by its entry in
`TrolleyWireVehicles.ini`, described next.

An enabled `[vehicle:<name>]` section of `TrolleyWireVehicles.ini` whose `bus_file` is the bus's
`.bus` file declares the bus and tunes it. The name after `vehicle:` is free: the log uses it.
- **An entry that places the poles** (any of the `pole_base_*` and `contact_*` keys below) places
  them as it says, all eight keys then being needed. The model is not looked at.
- **An entry that places none of them** takes the poles from the model of the part that carries
  them (`pole_carrier_bus_file`, else the bus itself); its other keys apply. If that model has no
  working poles, the entry cannot be used.

### Where the shoe meets the wire

For a pole taken from the model, the wire runs on the shoe by one rule, the same for every model:
- the shoe's points are those of the meshes the shoe's turn moves that lie within 6 cm of the
  shoe's pivot, along the ground (a shoe is about 10 cm long; the pole's end, further back, is
  not counted);
- the wire runs straight above the pivot, its centre 6 mm (the radius of a contact wire of 85 to
  107 mm²) below the shoe's highest point, so nothing of the shoe stands above the wire's top;
- and the groove (the highest point within 1 cm of the pivot's line) stays at least 2 mm below the
  wire's centre, so the wire seats in it.

Mesh files keep their points Direct3D's way (y up, z forward); they are read as the model's frame
(z up), as for drawing. If no point is found, or the place found is more than 25 cm from the pivot,
the shoe's pivot stands for it and the log says so. `shoe_contact_height_offset` still applies
on top.

Depot finds a trolleybus by its model on its own; OMSI 2's plugin knows a trolleybus only by its
entry.

Coordinates use the bus's own frame, in metres:
- `x` is to the right, so the left side is negative;
- `forward` is along the bus;
- `height` is up.

An example (the numbers are only an illustration; measure your own bus):

```ini
[vehicle:my_trolleybus]
enabled=1
bus_file=Vehicles\My_Trolleybus\My_Trolleybus.bus

; pole pivots on the roof
pole_base_left_x=-0.30
pole_base_right_x=0.30
pole_base_forward=-1.80
pole_base_height=3.40

; shoe at rest on the hook, poles down
contact_left_x=-0.30
contact_right_x=0.30
contact_forward=-7.60
contact_height=3.45
```

### Keys that must be there

- `bus_file`
- unless the poles come from the model, all of these:
  - `pole_base_left_x`, `pole_base_right_x`, `pole_base_forward`, `pole_base_height`
  - `contact_left_x`, `contact_right_x`, `contact_forward`, `contact_height`

### Keys that may be left out

| Key | Use |
|---|---|
| `enabled` | `0` skips the entry |
| `pole_carrier_bus_file` | for an articulated bus: the `.bus` of the section that carries the poles |
| `shoe_contact_height_offset` | raises (`+`) or lowers (`-`) the drawn shoe on the wire, in metres; without it, the value from `[global]` of the parameter file, or 0 |
| `manual_capture_distance` | how far a raised pole looks for the wire; without it, the value from `[global]` |
| `yaw_factor_left`, `yaw_factor_right`, `pitch_factor`, `shoe_factor_left`, `shoe_factor_right` | scale the angles written to the model's script variables (1 when left out) |
| `contact_reach_release_error_m`, `contact_reach_release_time` | how far, and for how long, the wire may be out of reach before the pole leaves it; without them, the values from `[physics]` |

A section that lacks a key it must have, or has a value that is not a number, is skipped. The
log names the key, and the bus runs as an ordinary bus.

The bus's model draws the poles, through the usual `shtanga_*` script variables of the
convention. Depot writes these variables, so the bus's own scripts and model work unchanged.

## The parameter file

`TrolleyWirePlugin.cfg` is read as the plugin wrote it.

Keys Depot reads but does not use:
- `[global] active_map`, `debug_level`, `tile_lock_radius`: Depot knows which map is loaded and
  where the bus is.
- the `*_chance` keys of `[sound]`: every switch and crossing passed is heard.
- `spark_sample_gain`: the spark recording is brought up to full scale anyway.

A spark is heard as long as it flashes (`duration_min_ms` to `duration_max_ms` of `[sparks]`):
an excerpt of `iskra.wav` that long, faded in and out, starting at one of the recording's loud
cracks (a different one each time). The whole recording, almost two seconds of crackle, is never
played for one spark. Up to three more recordings may sit beside it, `iskra_2.wav` to
`iskra_4.wav`: each spark is drawn from those the content has, a different one each time.

The `[sound]` and `[sparks]` sections may be left out. The poles still work without them, but
the wire makes no sound and does not spark.

## The map

The map needs nothing new:
- **Wire.** A spline is wire when its `.sli` path contains one of the `spline_keywords` of the
  parameter file.
- **Switches and crossings** are recognised by their object's path:

| Object | Path contains |
|---|---|
| Y switch | `Troll_strelka_out_02` or `Troll_strelka_out_03` |
| left or right branch switch | `chave_segmento_esquerda_depot` or `chave_segmento_direita_depot` |
| crossing | `OnKrest` or `TwoKrest` |
| wire sound marker | `Troll_podves_02` |

## Driving

- **Put a pole on the wire.** Click a pole on its hook and hold the button: the pole is in
  your hand and follows the mouse pointer. Bring its end to the wire of its own side and let
  go: within 0.75 m of the wire the shoe takes it at once, however far the bus stands from
  the wire's line. Let go away from the wire and the pole goes back down to its hook. A click
  let go without moving the mouse raises the pole onto the wire over its hook.
- **Lower a pole.** Click a pole on the wire to lower it. The vehicle's retract control takes
  both poles down.
- **Switches.** The throttle chooses the way. Pressed through the switch, the shoes take its left
  way; coasting, they take the right way. A crossing is always passed straight on.
- **Leaving the wire.** Too fast through a switch or crossing, too far from the wire's line, or
  too hard a pull sideways, and a pole leaves the wire. The retriever then pulls it down to its
  hook.

## AI trolleybuses

A timetable or traffic bus that is a trolleybus (by its model's poles or by an entry, as above)
runs on the wire too. This is Depot's own: OMSI 2's plugin drives the player's trolleybus only.

- **Poles.** They go up by themselves wherever a wire is in reach over their hooks, and stay
  on their hooks where there is none (a depot without wire, a street off the network).
- **Switches.** The shoes take the way the bus has taken: the way whose wire leads towards the
  pole's foot, which has passed the switch by the time the trailing shoe reaches it. The
  throttle plays no part.
- **Leaving the wire.** The same rules as for the player, but for the switch and crossing
  speed limit: an AI bus does not slow for it, so it does not apply. A pole that left the wire
  goes back to its hook and up again by itself.
- **Sounds.** Its switches, crossings and sparks are heard from outside.
- **What the poles show.** The AI bus's model shows its poles with the same `shtanga_*`
  variables as the player's: its scripts' variable lists must name them, as the convention's
  scripts do.

## When something does not work

The log is `%USERPROFILE%\.depot\game.log`. Look for lines that start with `trolleybus:`.

| What you see | What to check |
|---|---|
| The log does not mention trolleybuses at all | Both `Plugins\` files are in place. |
| The bus has no poles to click | The entry's `bus_file` is the bus you are driving. The log names any key the entry lacks. |
| A pole finds no wire | The log says where the nearest wire is. If it says there is none, the map's wire splines do not match `spline_keywords`. |
| The shoe floats above the wire or sinks into it | If the bus's entry places the poles, its `contact_*` keys set where the shoe meets the wire; leave them out to take it from the model. From the model, the debug log line `trolleybus: shoe 0 of ...` says how many of the shoe's points were found and where the wire lies, and a warning says when the pivot stands for it. `shoe_contact_height_offset` in the bus's entry fine-tunes the height. |
| Switches are silent | `Sounds\AckerTroll\` is in place, and the parameter file has a `[sound]` section. |
