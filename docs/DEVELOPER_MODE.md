# Developer mode

Status: **in progress**. The mode can be switched on, a game in it says so, and the first
tool, the inspector, shows the script variables of any vehicle or scripted object. Editing,
reloading and the run record follow. The design is in
[#500](https://github.com/OmsiModsBR/depot/issues/500).

Developer mode is for people who make or test vehicles and maps: a live view of a running
vehicle or object (script variables, physics, world interactions) drawn over the game's
picture, with changes made there applied by the game. These tools are the Depot's own. They
carry no claim of matching OMSI 2's internals, and a run in which a change was applied is not
a 1:1 comparison run.

## Switching it on

There are two ways, and both end in the same place: the game is started with `--dev`.

- **The parameter.** `depot --dev` opens the launcher in developer mode, for that run only;
  every game it starts gets `--dev`. A game started by hand takes it too
  (`depot --no-menu --map ... --dev`). It is kept in no file.
- **The launcher's setting.** Launcher → Settings → Developer → *Enable developer mode*,
  **off by default**, stored as `developer_mode` in `settings.cfg`. With it on, the launcher
  starts its games with `--dev` as well.

What holds in both cases:

- **The game reads only its own parameter.** It reads no setting for the mode, no `env.txt`
  and no environment variable, so a file another program can write does not switch the tools
  on in a running game. The parameter is not listed in `--help`.
- **Without it nothing exists.** A game started without `--dev` has no developer tools, no key
  for them and no extra work: it is the game as it was before this mode.
- **A run in developer mode says so**: a "Developer mode" badge at the bottom left of the
  game's picture, and a line in `game.log`.
- **Vanilla (DirectX 9) draws no developer tools**, the badge included. A game started in
  developer mode there logs that and runs as usual; choose Vanilla+ to use the tools.
- **Another launcher** (`OMSI_LAUNCHER=<program>`) is a program with a command line of its
  own: `depot --dev` opens it without handing the mode on, and logs that. A game started
  with `--dev` has the tools whoever started it.
- The Settings section is listed with the Depot engine only; in OMSI 2 mode it is not shown.
- Nothing is sent anywhere. There is no telemetry and no network listener.

## The inspector

A click on the "Developer mode" badge opens a panel down the left side of the picture; another
click closes it. The panel has three pages:

- **Variables**: every numeric script variable of the chosen object, with its value as the
  scripts of the frame left it. *Filter by name* narrows the list (any case, anywhere in the
  name). A value that changed within the last second is shown in amber.
- **Text**: the object's string variables.
- **Objects**: what can be chosen, each with its distance from the camera: the player's
  vehicle, the vehicles placed in the world, the 60 nearest vehicles of the AI traffic and the
  60 nearest scenery objects with scripts within 400 m. A click chooses one and goes back to
  its variables. When the chosen object leaves the world (its tile is unloaded, the AI vehicle
  is removed), the inspector goes back to the player's vehicle.

What it does and does not do:

- **It only reads.** Once a frame, after the scripts ran, the values of the chosen object are
  copied for the panel. Nothing is written back, and nothing is read while the panel is
  closed. A run with the panel open is still a 1:1 comparison run.
- **The mouse over the panel is the panel's**, and while the filter's field has the keyboard
  (a click in it; Escape, Enter or a click elsewhere gives it back) the keys are the field's.
  Everything else stays the game's, the keys included.
- The names shown are the content's own (its `varlist` files and the game's built-in lists).
  The values are the Depot's; they carry no claim about OMSI 2's internals.
- While the Esc menu is open the panel is not drawn (the badge stays) and takes no click.

## What is planned (not in this version)

In order, one change each (see #500):

1. The launcher-owned local socket and the game's side of it, behind a trait. The message types
   and framing already exist in the `omsi-devtools-proto` crate. Only a tool window in the
   launcher needs it; the tools drawn in the game do not.
2. Variable viewer (done, read-only: the inspector above), then editing and the macro/toggle
   status bar.
3. Physics view and editor, save to `.bus` with a backup of the original.
4. Mirror editor, 5. camera editor, 6. hot reload of scripts and sounds.
7. In-game overlays (bounding box, axles, centre of gravity, pivots), drawn only when the tool
   asks for them.
8. The run record written by the launcher and the recorded-session viewer. The format and the
   writer exist already (below); nothing writes a record until the socket of step 1 exists.

The tools drawn in the game need no connection to the launcher. A tool window in the
launcher, if one is built later, gets its data over the launcher-owned local socket of step 1,
which the game opens only in developer mode.

## The run record (format)

A run record is what the launcher receives from the game during one session, kept as a file to
open later as graphs. The `omsi-devtools-record` crate writes it; **nothing calls it yet**, so
no record is written by this version.

- One file per session, next to `game.log`: `run-<date>-<time>.jsonl` (UTC), for instance
  `run-20261122-101500.jsonl`.
- **JSON Lines**: one JSON object a line, its kind in `t`, which comes first.
- **The last 5 sessions are kept.** The oldest record is removed when a new session starts,
  never while one is written. Other files of the folder are not touched.
- **50 MB at most per file.** A record that reaches the limit ends with the line
  `{"t":"truncated"}`, whose room is always kept free, and takes no more lines. (The text logs
  have their own limit of 30 MB, see [LOGS](LOGS.md).)
- Only the launcher writes it, and only with developer mode on. Nothing is sent anywhere.

| Line | Fields | Meaning |
|---|---|---|
| `{"t":"run",...}` | `protocol`, `build`, `started` | the first line: the protocol version and the build the game named in its hello, and when the record started (RFC 3339, UTC) |
| `{"t":"snap",...}` | `frame`, `sim_s`, `vars`, `phys` | a snapshot: the variables that changed since the previous one, by name (a number or a text; a number that is not finite is `null`), and the physics after the last substep of the frame (`position`, `velocity`, `wheels` with `load_n`, `slip`, `suspension_travel_m`). `vars` and `phys` are left out when the snapshot has none; a snapshot with neither writes no line |
| `{"t":"ev",...}` | `frame`, `kind`, `name` | a `macro`, `trigger` or `toggle` that fired, with the frame it fired in |
| `{"t":"cmd",...}` | `frame`, `cmd` | a command the game applied at that frame: `{"set":<name>,"value":<value>}`, `{"reload":<file index>}` or `{"subscribe":[<names>]}` |
| `{"t":"truncated"}` | | the last line of a record that reached the limit |

A record with a `cmd` line is of a run the tool changed. Such a run is not a 1:1 comparison
run. CSV for graphs is an export made from a record later; the record is the only source.
