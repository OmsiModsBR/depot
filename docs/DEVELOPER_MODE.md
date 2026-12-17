# Developer mode

Status: **in progress**. The mode can be switched on, a game in it says so, and the first
tool, the inspector, shows the script variables of any vehicle or scripted object and can
record them to a file, and a variable can be changed from it. Reloading and the editors
for physics, mirrors and cameras follow. The design is in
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
- **Every graphics mode has the tools**: Vanilla (DirectX 9), Vanilla+ and Enhanced draw the
  badge and the panel alike, with the interface's own drawing. (Vanilla not yet checked in
  the game.)
- **Another launcher** (`OMSI_LAUNCHER=<program>`) is a program with a command line of its
  own: `depot --dev` opens it without handing the mode on, and logs that. A game started
  with `--dev` has the tools whoever started it.
- The Settings section is listed with the Depot engine only; in OMSI 2 mode it is not shown.
- Nothing is sent anywhere. There is no telemetry and no network listener.

## The inspector

A click on the "Developer mode" badge opens a panel down the left side of the picture; another
click closes it. The pages' buttons sit on one line that keeps every name whole: where they
do not all fit, the line rolls sideways with the mouse wheel over it, and the chosen page's
button is rolled into view. The panel has thirteen pages:

- **Variables**: every numeric script variable of the chosen object, with its value as the
  scripts of the frame left it. *Filter by name* narrows the list (any case, anywhere in the
  name). A value that changed within the last second is shown in amber.
  A click on the small ring at the left of a line pins that variable to the top of the list,
  where it stays whatever the filter says; another click lets it go. Up to 32 can be pinned.
  The pins are names and last for the run: another object with a variable of a pinned name
  shows it at the top too.
  Between a variable's name and its value, small and faint, stands where a script last wrote
  it: the script file's name and the line (`cockpit.osc:120`). It counts from the moment the
  object's trace began (the page showing it, or before that the Events page or a record of
  the same vehicle): a variable no script wrote since (one only `{init}` sets, or one only
  the game itself writes) has none. The Aachen ibox script, whose lines the game
  corrects when it loads it, can show lines shifted from its file after the place of the
  correction. Only the scripts' own stores are counted (`(S.L.x)`,
  `(S.$.x)`): when the game writes a variable too (an engine variable, a callback's result, a
  value changed from this panel), the place shown is still the last script line that wrote
  it. After the scripts are reloaded the places start anew. While the Variables or Text page
  is shown, the chosen object's script machine keeps that trace, of the writers alone: a
  vehicle's triggers and macros are noted only while the Events page is shown or a record
  is written. The scripts never read it, so the object runs the same with it and without
  (tested). To say where, the compiled scripts keep the line of each instruction: 8 bytes
  per script line that gives instructions, once per vehicle or object type, in every game.
  While a variable is pinned a graph above the list draws its value over the last 20 seconds
  of the simulation's time (a pause stops it): the first four pinned variables the object
  has, each in its own colour and up its own range, which the legend below the graph gives
  (lowest … highest). A dashed red line across the graph marks a moment a command of the panel
  changed the simulation. The graph is kept from the readings the panel takes anyway, at
  most 60 points a second; another object, or a session loaded again, starts it afresh.
  Below the object's own variables, under *System variables, read only*, are the values the
  game keeps itself and the scripts read as `(L.S.name)`: `Timegap`, `GetTime`, `NoSound`,
  `Pause`, `Time`, `Day`, `Month`, `Year`, `DayOfYear`, `mouse_x`, `mouse_y`, `PrecipType`,
  `PrecipRate`, `coll_pos_x/y/z`, `coll_energy`, `Weather_Temperature`, `Weather_AbsHum`,
  `wearlifespan`, `AutoClutch` and `SunAlt`. No varlist declares them. The page lists every one
  of them for every object, whether its scripts read it or not. `wearlifespan` says how
  long the vehicle's wearing parts last (1 normal; the maintenance option sets the player's,
  every AI vehicle has 1 500 000): the scripts multiply every random part lifetime they draw
  by it. The filter narrows them too; they cannot be pinned or changed from the page. A
  vehicle whose varlists (or the game's `program/varlist_roadvehicle.txt`) declare a
  variable of the same name, such as `wearlifespan`, has it among its own variables as well,
  with the value the game gave it when the vehicle was made.
- **Text**: the object's string variables, each with where a script last wrote it, as on
  the Variables page.
- **Constants**: the constfiles of the chosen object's scripts, in the order its file lists
  them, each with its `[const]` values and its `[newcurve]` curves (each curve's points
  below it), read only. They are the values the scripts were compiled with: the files as
  they were when the vehicle or object was loaded, or at its last **Reload**, not as they
  are on the disk now. A name another line gives again, later in the same file or in a
  later file (in any case), is written faint, since the scripts use the later value. A
  file that could not be read is listed with *Not read*. *Filter by name* narrows the
  constants and curves as on the Variables page (one filter for both pages). A coupled
  part runs no scripts of its own, so only the chosen object's constfiles are listed.
- **Setvar**: the variables the chosen vehicle's paint schemes set with their `[setvar]`
  lines (the `.cti` files and the model's own list), to change in the running vehicle. The
  vehicle's own scheme is named at the top (or *The model's own textures*). Each variable is
  listed once: those its own scheme sets first, in the scheme's order, then those only other
  schemes set. A line shows the value its own scheme sets (a dash: it sets none) and the
  value the variable holds now, in amber when that is another (a script or a change wrote it
  since the vehicle was made). *No variable*: the scripts declare no variable of that name,
  so the `[setvar]` sets nothing. A click on a line types a new value, sent with Enter and
  applied as on the Variables page (see "Changing a variable": the same checks, the same
  point of the frame, the run marked as changed, a `cmd` line in a run record); **Revert**
  gives every variable that holds another value its scheme's back, each as a command of its
  own. Only the running vehicle changes: no file is written, and the textures stay those of
  its scheme. A scenery object has no paint schemes.
- **Physics**: the chosen vehicle's motion as the physics left it after the frame, read
  only: what moves it (its rigid body or the kinematic model), the physics mode, mass,
  position, heading, pitch, bank, speed, acceleration without gravity, steering angle and the
  driver's controls; per wheel its speed and suspension travel; per coupled part the angle of
  its joint. A vehicle on its rigid body (the player's) also shows the road grade, whether it
  skids, and per wheel the load, whether it stands on the ground, whether the tyre grips,
  slips or is locked, the ground's friction and its surface kind. Engine, gearbox and brake
  values are the vehicle's script variables and are on the Variables page. The values are
  copied once a frame while the page is shown; a scenery object has no physics to show.
  Its **File values** view lists the physics numbers of the player's vehicle's file and
  lets them be changed (see "Changing the vehicle's file values" below).
- **Cameras**: the mirrors, the driver's cameras and the passenger cameras of the player's
  vehicle's file, to change and save (see "The mirrors" and "The driver's and the
  passengers' cameras" below).
- **World**: where the chosen object stands and what is around it, read only: its position
  and tile; the nearest street lane of the traffic's network within 50 m (its number, how far
  along it and away from its line the object is, its width, its speed limit and whether the
  map or the street's default gave it, how many lanes go on from its end, and the traffic
  light at its entry with the state it shows and the seconds it keeps it); how many AI
  vehicles there are and, for a vehicle, the nearest other vehicle in its line of travel
  (within 150 m ahead and 2 m to either side of the line through its origin). For the
  player's vehicle also how many ride in it and the duty (line, tour, trip, next stop and its
  distance, whether it stands at the stop). The light's state is the number its phase gives
  its lamps. The values are copied once a frame while the page is shown. Collisions and the
  doors' state are not on this page (the doors are script variables).
- **Events**: the triggers asked of the chosen vehicle (a key, a click in the cab, the game
  itself), newest first, each with the simulation's time and the frame at whose start the
  game took it. A trigger the vehicle's scripts have no block for is written dim. Under each
  trigger come the macros its block ran, in order, further in the deeper they were called
  (a macro that a macro called); past 64, or when the trace was full, a line says how many
  more there were. When the trace was full in a frame, nothing is said of that frame's
  `{frame}` macros (the list would lack some). The macros
  that the vehicle's `{frame}` blocks run are not listed frame after frame: a line says when
  one *started in {frame}* (it ran in this frame and not in the one before; when the page
  opens, every macro the frame runs) and when one *stopped in {frame}*. While the game stands
  still nothing is said of them. A macro is named as its block was written; two
  `{macro:...}` headers over one body show the first name. The latest 200 events are kept.
  The list starts when the page is opened (or with a run record, which asks for the
  triggers too) and is of one vehicle: choosing another, or leaving the page and closing the
  panel with no record being written, empties it. While the page is open or a record is
  written the chosen vehicle keeps a list of the triggers asked of it, and its script
  machine notes the macros it runs; the game takes both at the start of each frame. The
  scripts and the physics never read them, so the vehicle runs the same with them and
  without (tested). Without a trace the machine runs its blocks on a path that does not look
  at it at all. A scenery object's triggers and macros are not shown yet.
- **Perf**: where the frames' time goes, made anew twice a second: a frame's time, the
  game's frame rate and its 1 % low, and what each stage of a frame took per frame over the
  last half second, the costliest first (the 24 costliest that took 0.05 ms a frame or
  more, as in the game's profile report; a stage with a dot in its name is
  a part of the one before the dot, and `acquire`, `present` and `gpu` are time spent
  waiting for the graphics card). The page times nothing itself: it reads the sums the game
  keeps of its stages anyway.
  Above the stages, **GPU, per timed frame**: what each render pass took on the graphics
  card over the last half second, the longest first (`(all passes)` is the whole frame on
  the card; the mirrors' passes are named `mirrors: ...`), and how many frames were timed.
  The card times one frame at a time, and only while the Perf page is shown: a game started
  with `--dev` opens its graphics device able to take timestamps (where the card has them),
  and no pass carries one until the page asks. Vanilla's DirectX 9 renderer does not time its
  passes ("not in DirectX 9"), nor does a card without timestamp queries ("not on this
  graphics card"). `OMSI_GPU_TIMERS` still times every frame's passes from the start, for the
  log.
  Then **Memory, as the game counts it**: what the scene keeps on the graphics card, made
  anew with the other numbers twice a second: the textures (against their budget, the
  setting or what the card is taken to hold, past which the far scenery textures lose their
  finest level), the meshes' buffers and the per-draw data, in MB of 10^6 bytes (the unit of
  the texture memory setting), and a discrete card's own memory in MiB as the system tells
  it ("not known for this card" where it does not, and under DirectX 9). These are the sizes
  the game put up, not what the driver reports: the
  render targets and the driver's own memory are not in them, and under DirectX 9 they are
  the game's own books of what it handed the device. Draw counts are not on the page yet.
- **Objects**: what can be chosen, each with its distance from the camera: the player's
  vehicle, the vehicles placed in the world, the 60 nearest vehicles of the AI traffic and the
  60 nearest scenery objects with scripts within 400 m. A line over the list says so. People and
  scenery without scripts run no script and are not listed. A click chooses one and goes back to
  its variables. When the chosen object leaves the world (its tile is unloaded, the AI vehicle
  is removed), the inspector goes back to the player's vehicle.
- **Recording**: the markers the run record gets (see "Markers" under the run record below):
  a switch for each kind, the deceleration from which a braking is hard, the **Mark**
  button while a record is written, and the markers of the record, newest first.
- **3D**: drawings over the world, each switched on by itself (see "Drawings over the
  world" below).
- **Cargo**: weights put in the player's vehicle to see how it reacts, without a loaded line.
  The weight in the field (80 kg at first; `-` and `+` change it by 10 kg, 60, 80 and 100 set
  it, a click on the number types it) goes in every passenger place (*All places*), in the
  places clicked on the plan of the cabin (seen from above, front to the right; a seat is a
  square, a standing place a dot), or anywhere inside the cabin (a click on empty floor puts a
  free weight, a drag moves it). A click on a weighed place or a flag chooses it, and the
  weight in the field is then its own; *Remove weight* takes it away, *Clear* takes all. Each
  weight also shows in the picture as a flag over its place, with its kilograms while there are
  twelve or fewer (the chosen one always). The page adds up the weights in all and in each
  section of an articulated vehicle.
  A weight is handled like a person of that mass at that place: it weighs on the section it is
  in (behind an articulation joint, on the rear section) and moves that section's centre of
  gravity and inertia, in Project Depot Physics only. On OMSI Classic physics the page says so
  and puts nothing. It is not written to any vehicle file or save; the weights go with the
  vehicle (another vehicle has none) and with the run. A change counts as one command that
  changed the simulation (the badge says *changed*; a drag is one change, counted when the
  weight is let go), and a run record being written gets a `cmd` line with the weights the
  change leaves (`{"cargo":[[x,y,z,kg],...]}`).
  Where a place is weighed, the weight is centred where the game centres a passenger kept
  on it (the body of the map's first kind of person, seated or standing, facing the way the
  place does); a free weight is centred as high over the cabin's floor as a person standing.
  On a map without people the weights lie at the places' own points and on the floor.

What it does and does not do:

- **Looking only reads.** Once a frame, after the scripts ran, the values of the chosen object are
  copied for the panel. Nothing is written back, and nothing is read while the panel is
  closed. A run with the panel open is still a 1:1 comparison run.
- **The mouse over the panel is the panel's**, and while the filter's field has the keyboard
  (a click in it; Escape, Enter or a click elsewhere gives it back) the keys are the field's.
  Everything else stays the game's, the keys included.
- The names shown are the content's own (its `varlist` files and the game's built-in lists).
  The values are the Depot's; they carry no claim about OMSI 2's internals.
- While the Esc menu is open the panel is not drawn (the badge stays) and takes no click.
- The badge, the panel's heading, its tabs, its notes and its status line are in the
  interface's language; a vehicle's, a variable's or a file's name is written as it is. The
  badge is as wide as its text in that language. The log and the run record keep the English
  of the same messages.

## Drawings over the world

The **3D** page has a switch for each drawing. A drawing that is on stays on with the panel
closed, for the rest of the run; none is on when a run starts. They are drawn over the
game's picture with the interface's own drawing, so every graphics mode draws them alike
(Vanilla's DirectX 9 not yet checked in the game). They are drawn through walls and the
bus's body, and are left out while the Esc menu is open.

- **Wheel forces**: for the chosen vehicle, per wheel a dot where the tyre stands and a
  short white line the way the wheel rolls (its steering); while it stands on the ground an
  arrow up along the body, 1 m for 25 kN of load, with the load written at its tip. Green: the
  tyre grips; amber: it spins or skids; red: a brake locked it; grey: the wheel is off the
  ground. Only a vehicle on its rigid body (the player's, and the coupled parts that have a
  body of their own) has tyre forces; for any other the page says so. The load is the
  vertical force the ground carries; the tyres' forces along and across the road are not
  drawn yet.
- **Centre of gravity**: for the chosen vehicle on its rigid body, per body (with the coupled
  parts that have one of their own) where its mass is centred with what it carries (the
  people aboard), drawn as a dot with the body's three axes through it, a plumb line down to
  the lowest point its tyres stand on, and its mass in kilograms (as on the Physics page)
  over it; and, when the load moved it, the empty body's centre (the file's `[cog]`) as a
  blue ring joined to it.
- **Lanes and splines**: the lanes of the traffic's network with a point within 120 m of
  the camera (the stretch within reach, nearest first), each a line with an arrow head every
  10 m the way it runs: streets grey, pavements green, rails brown, flight paths blue. The
  lane the chosen vehicle is on (an AI vehicle's own; for another vehicle the nearest street
  lane within 60 m, as on the World page) is thick and yellow. Under them, in white, the
  middle line of each spline the lanes were laid along, found from its lanes (a lane moved
  back across by its offset). That puts it in the right place in plan, but at its lane's
  height: on a banked curve, or from a path laid above the spline, the line can sit a few
  decimetres high or low (the network keeps neither). A spline without a `[path]`, and an
  object's paths, have no middle line here; the drawing needs a map with its traffic network
  loaded.
- **AI paths**: for the 60 AI vehicles nearest the camera within 150 m, the way each drives
  next, 90 m ahead of where it is on its lane: its lane on, then the lanes it chose for
  after it (or its route's, for a timetable bus); during a lane change, the lane it moves
  over to. A red bar across the way where it waits (the line it gives way at, the light it
  stopped for), and an orange line to the vehicle it follows. The chosen AI vehicle's way is
  wider and brighter. Metres are counted as the traffic counts them, along each lane (a
  gap between one lane's end and the next one's start costs none). The way is its plan as it
  stands after the frame: the vehicle may change it.
- **Collision shapes**: the boxes the collisions are tested against within 40 m of the
  camera (the 800 nearest), each its twelve edges: the scenery objects' boxes and the parts
  of their collision meshes white, posts that break off when hit amber, the AI vehicles'
  boxes blue, and the box of the player's vehicle (and of its coupled parts that have a body
  of their own) green. A post the player's vehicle knocked over is left out, as the vehicle no
  longer collides with it. A box is drawn upright from its foot to its top, turned as it lies on
  the ground; a body's pitch and roll are not drawn. The drawing needs a map.

What holds for every drawing:

- **Reading only.** Once a frame, while a drawing is on, what it shows is copied from what
  the simulation left after the frame and laid onto the picture by the camera's matrix.
  Nothing is written back; a run with drawings on is still a 1:1 comparison run.
- **No drawing, no work.** With every switch off nothing is copied or drawn.
- **One window only.** With three screens or a headset the drawings are not made, and the
  page says so.
- **Bounded.** The drawings together hold at most 12 000 lines, 2 000 dots and 64 texts
  a frame, in the order of the page's switches; a drawing cut short by that says so under
  its switch. A line is drawn only as far as it shows (cut at the camera and a little past
  the picture's sides), and a value that is not a number (a vehicle whose physics blew up)
  is not drawn at all.
- **Some cost while on.** The drawings are laid onto the picture on the CPU: each line
  becomes two flat bands of the interface's drawing (its dark edge and its colour), so a
  picture near the 12 000-line cap adds work to the frame (the Perf page shows it under the
  interface). With every switch off there is none.

## Changing a variable

A click on a line of the Variables or the Text page puts its value in a field. Type the new
value; **Enter** sends it, **Escape** or a click elsewhere drops it.

- **One point of the frame.** What was sent waits, and the game applies it at the start of
  the next frame, before that frame's input and scripts, so no frame sees half of a change.
  This is the only place the developer tools change the simulation.
- **Checked first.** A number must be a finite number (a decimal point or a comma); a text
  may have 1024 characters and no control characters; the name must be one the object has.
  What does not pass is not applied, and the panel's status line says why. The check is
  made when the value is sent and again at the start of the frame, where the write happens.
- **Enter on a value that was not typed over sends nothing**: the field shows the value as
  the panel shortens it, and sending that would change the variable.
- **While the game is paused** a command is applied the same way, at the start of the next
  frame drawn, and is marked like any other; the panel shows the new value.
- A value being typed is dropped when the lines become another vehicle's (the player sat
  in another one).
- **What it does.** The variable's slot gets the value, as the `--setvar` and `--setstr`
  parameters set one. A variable its script writes every frame holds the value for that
  frame and is then written again by the script; an input or a state the scripts only read
  keeps it.
- **Any object.** The player's vehicle, a placed vehicle, an AI vehicle or a scripted scenery
  object, whichever is chosen.
- **The run is marked.** A run in which a command was applied is **no 1:1 comparison run**.
  From the first one on, for the rest of the run, the badge reads "Developer mode · changed",
  the status line counts the commands, `game.log` has a line for each (the first with a
  warning), and a run record being written gets a `cmd` line. While a record is written
  the badge reads "Developer mode · changed · REC". A record started after a command was
  applied begins with a `changed` line, since those commands are no lines of it.
- A run in developer mode in which nothing was sent is unchanged by all this: the readings
  stay read-only.

## Reloading a vehicle's scripts

The **Scripts** button of the panel compiles the chosen vehicle's scripts again from their
files as they are now and puts the result in the running program's place, without loading
the vehicle again. Edit a `.osc` or a constfile, press Scripts, and the next frame runs it.

- **One point of the frame, whole or not at all.** The reload waits for the start of the
  next frame, as a changed variable does. Every program is compiled and checked before any
  is put in use; when one is refused, all stay as they were and the vehicle goes on with
  the scripts it had. The status line and `game.log` say why.
- **Refused: a new script error.** An error the running program does not have (as the log
  writes it, with file and line). Errors the vehicle already had when it was loaded do not
  stand in the way; one more of the same kind in the same file does.
- **Refused: other variables.** The varlists and stringvarlists must name the same
  variables in the same order, because the running vehicles' values are kept by their
  place. To add or remove a variable, load the vehicle again.
- **What is kept.** Every vehicle keeps the values of its variables; `{init}` does not run
  again (a vehicle that appears after the reload runs the new `{init}`).
- **What stays from the scripts as they were.** What the game worked out when the vehicle
  appeared or the player sat down: which keys open which doors, whether the gearbox is a
  manual one, how the bus is started, constants read once. A text being typed into the
  ticket printer or the destination unit by the game goes on with the old scripts until
  it ends. To test changes to exactly these, load the vehicle again.
- **Which files.** The script, varlist and constfile names the vehicle file listed when it
  was loaded; a changed list in the `.bus` file itself needs the vehicle loaded again.
  Sounds, models and the `.bus` values are not reloaded.
- **Which vehicles.** Every loaded vehicle of the same vehicle file, the player's, the
  traffic's and the timetable's copies alike (also those the timetable sends out later),
  with the coupled parts of the chosen one.
- **The run is marked** as by a changed variable: the badge, the status line, `game.log`
  and a `cmd` line `{"reload":"scripts"}` in a run record being written.
- **Memory.** A program that was replaced stays in memory until its vehicle type is
  unloaded, so a session with very many reloads grows by one compiled program of the
  vehicle per reload. Load the map again to give it back.
- A game that was not started in developer mode has no reload: its vehicles run the
  program they were loaded with to the end.

### A scenery object's scripts

With a scripted scenery object chosen (Objects page), the same **Scripts** button compiles
the scripts its `.sco` names again and puts them in place, by the same rules: at the start
of the next frame, whole or not at all, refused for a new script error or for varlists
that no longer name the same variables in the same order.

- **Which objects.** Every loaded object of the same `.sco` file: the scripted objects and
  the traffic lights' lamps alike. The object type takes the new program too, so an object
  of a tile loaded afterwards runs it and its new `{init}`.
- **What is kept.** Every object keeps its variables' values, the strings the map gave it
  included; `{init}` does not run again.
- **What stays as it was.** What the game worked out when the object was placed: whether
  it needs updating every frame at all (an object without a `{frame}` that gets one needs
  its tile loaded again), and whether it shows the buses due at its stop. An object on a
  tile that is being loaded at the moment of the reload may come in with the old scripts;
  the next reload gives it the new ones.
- **What is not reloaded.** The `.sco` file itself (a changed script list in it needs the
  map loaded again), the model and the sounds. An object that is only in the list for its
  pages (`[htmltexture]`) has no scripts of its own to reload; the status line says so.
- The `cmd` line of the run record is the same `{"reload":"scripts"}`.

## Reloading sounds

The **Sounds** button of the panel reads the chosen object's sound configurations and the
sound files they name again, and makes its sounds anew from them, without loading the
vehicle or the map again. Edit a `sound.cfg` or replace a `.wav`, press Sounds, and the
next sounds are the new ones.

- **Which files.** For a vehicle: the `[sound]` and `[sound_ai]` configurations of its
  vehicle file and of its coupled parts' files. For a scenery object: its `.sco`'s
  `[sound]`. The `.bus` and `.sco` files themselves are not read again (a configuration
  named anew in them needs the vehicle or the map loaded again).
- **One point of the frame, whole or not at all.** At the start of the next frame, as a
  script reload. Everything is read first; nothing is changed when a configuration cannot
  be read or when a sound file that the game had read cannot be read any more (a broken
  `.wav`). The status line and `game.log` say why. A file that is not there (missing
  before, or named anew) does not stand in the way: the game plays on without it, as when
  it loads the sounds, and the status line says how many are missing and names the first.
- **Which sounds.** Every loaded holder of one of the configurations: the player's vehicle
  at once (its sounds stop and start again from the new files), the traffic's vehicles and
  the scenery objects (scripted objects and traffic light lamps) of the same files the next
  time they are within earshot, which for those near is the next frame. A sound that is
  playing stops; a looping one starts again when its conditions hold.
- **What is not reloaded.** The trolleybus wire sounds and the sounds the game itself plays
  (the radio, the people). The scripts are not touched, and nothing of the simulation
  depends on the sounds; the run is still marked as changed, as by every command (the
  badge, the status line, `game.log`, a `cmd` line `{"reload":"sounds"}` in a run record
  being written).
- **The frame waits for the reading.** The configurations and every sound file they name
  are read on the game's own thread at the start of that frame, so a bus with tens of MB
  of `.wav` files holds the picture for as long as reading them takes. It is a developer
  button, pressed by hand; the sounds the game loads in normal play are still read in the
  background.
- A game that was not started in developer mode has no sound reload.

## Changing the vehicle's file values

The Physics page has two views: **Reading** (the motion, above) and **File values**: the
physics numbers of the player's vehicle's `.bus` or `.ovh` file, in the file's order, with
the value the vehicle runs with now. They are the body's (`[mass]`, `[momentofintertia]`,
`[boundingbox]`, `[cog]`, `[schwerpunkt]`, `[rollwiderstand]`, `[rot_pnt_long]`,
`[inv_min_turnradius]`) and, per axle of `[newachse]`, its position, widths, wheel
diameter, spring, maximum force and damper.

The values that **only Project Depot Physics reads** stand among them, each where the file
gives it, with "Project Depot Physics only" on its line: the body's `[depot_design_travel]`
and, per axle, `achse_steer_angle`, `achse_steer_centring`, `achse_steel_share`,
`achse_spring_track`, `achse_roll_centre`, `achse_antiroll` and `achse_rebound_share`. They
are changed, reverted and saved like the others, within the bounds the file's own rules
give them. A vehicle on OMSI Classic runs the same whatever number they hold. What the file
says to that physics in words is shown and not changed: `[depot_physics]` beside the body's
heading, an axle's `achse_suspension` word beside the axle's. A value of these the file
does not give is not listed, and the panel does not add one to a file; where the file gives
one twice, the first is the one the game reads, and the one shown and written.

- **A click on a line** puts the value in a field, as on the Variables page. Enter sends it;
  the number is checked against the key's range first, which is wide enough for any bus,
  tram or car and refuses a slip of the keyboard (a mass from 0.01 to 1000 t, a wheel
  diameter from 0.05 to 10 m, a spring from 0 to 10⁹, and so on; the status line names the
  range). What does not pass is not sent.
- **It reaches the running vehicle at once**: at the start of the next frame, the one point
  where the tools change the simulation, the vehicle type's description gets the new value
  and the vehicle's rigid body is built again from it, keeping where the vehicle is, how it
  moves, its wheels' state, its steering axles' state and its load. A body the physics could
  not step (a number that is not finite once the body is built) is refused and the vehicle
  stays as it was. The run is marked as changed, as by a changed variable, and a run record
  being written gets a `cmd` line `{"file_value":<key>,"values":[...]}`.
- **The player's vehicle's file, for every vehicle of its type.** The values are changed
  from the player's vehicle only, but they are the vehicle type's: every vehicle the game
  holds of the very same type (a placed vehicle, an AI vehicle, a coupled part of one)
  reads them from that frame on, and its rigid body, if it has one, is built again too. A
  vehicle of the same file loaded as a type of its own keeps the values it was loaded with,
  and so does an articulated bus's rear section, whose file is another one. A change that
  would give the body another number of wheels is refused.
- **Each file keeps its own.** A vehicle left with changes (the player took another one)
  keeps them, and its Revert and Save, for when the player comes back to it.
- **The pages follow the player.** When the player takes another vehicle, the panel's title
  names the new one, the file values, the cameras and the Cargo page are the new one's, the
  part chosen of a coupled vehicle goes back to the first, and a number being typed for the
  vehicle before is dropped, not sent to the new one.
- **Every change is kept until the run ends**: the descriptions a vehicle type had stay in
  memory (one each), so that nothing still reading one is cut off.
- **Revert** puts every changed value back to what the vehicle was loaded with (or last
  saved), at the start of the next frame (`{"revert":"file_values"}` in the record). The
  line of a changed value says what it was.
- **Save to file** writes the changed numbers into the vehicle's file, which the panel names
  beside the button before it is clicked (from the game's `Vehicles` folder on). Only the number on
  each changed line is replaced; every other byte of the file stays as it was (comments,
  spacing, line ends, the text encoding). Before the file is written:
  - the file on the disk must still read as the vehicle was loaded from it; a file changed
    since is not written, and the status line says so;
  - a copy of the file as it was is kept in
    `~/.depot/backups/vehicles/<vehicle folder>/<date>-<time>/`, never in the vehicle's
    folder, and the panel shows where; the copy is of the very bytes the new text is made
    from;
  - the file written must read back as exactly the values wanted, or nothing is written;
  - right before it is replaced, the file must still hold those bytes: a file another
    program wrote meanwhile is not written over.
  A file inside an archive or a read-only folder is not written. A value that comes from the
  game's default (a key the file does not have, drawn faint as "default") can be changed
  for the run but not saved, because there is no line to put it on.
- A game that was not started in developer mode has none of this; its vehicles keep the
  values they were loaded with.

### The mirrors

The **Cameras** page lists the mirrors of the player's vehicle's file the same way: one
group a mirror, numbered as the game numbers them (`[add_camera_reflexion]`,
`[add_camera_reflexion_2]` and `[add_camera_reflexion_static]` blocks together, in the
file's order), with each value of the block: the place (x, y, z), the distance, the field
of view, the heading (yaw), the pitch, and the one more value of a
`[add_camera_reflexion_2]` block (extra).

- A changed value works as a physics value does: sent with Enter after its range is checked
  (a field of view from 1.1 to 179.9°, since the game draws one of 1° or less with 50°
  instead; angles within three turns, places within 100 m),
  applied at the start of the next frame, marked, kept for Revert and written by Save with
  the same checks and the same copy. Save and Revert take every changed value of the file,
  the Physics page's and this page's alike, and both pages count them all.
- The mirrors are drawn from the vehicle type's description every frame, so the next
  frame's mirror pictures show the change; no vehicle's body is built again for it, the
  player's nor another vehicle's of the type (only a physics value does that). The
  player's own turning of a mirror (the mirror keys) stays on top of the file's values.
- A coupled part's mirrors are its own file's and are not listed.

### The driver's and the passengers' cameras

The Cameras page's **Driver** and **Passengers** views list the file's
`[add_camera_driver]` and `[add_camera_pax]` blocks the same way, each list numbered in the
file's order, with the same values as a mirror (no extra value), the same ranges, and the
same live change, Revert and Save. The view of a camera follows its values at the next
frame drawn.

- **Look through it**, at the head of a camera, puts the game's view at that camera: the
  driver's view at a driver's camera, as the camera keys would choose it, or the
  passengers' view at a passenger camera. Only the view changes; it is no command and does
  not mark the run. From the outside view it moves the view into the vehicle, as the camera
  keys do; on foot it is refused (the panel's status line says so), since the walk keeps
  the camera. The way back from the schedule's or the ticket desk's view is kept, as the
  camera keys keep it, and nothing puts the earlier camera back by itself: the camera keys
  do.
- The schedule and ticket desk views (`[view_schedule]`, `[view_ticketselling]`) are
  driver's cameras and are listed among them; a coupled part's cameras are its own file's
  and are not listed.

## What is planned (not in this version)

In order, one change each (see #500):

1. The launcher-owned local socket and the game's side of it, behind a trait. The message types
   and framing already exist in the `omsi-devtools-proto` crate. Only a tool window in the
   launcher needs it; the tools drawn in the game do not.
2. Variable viewer with editing (done: the inspector and "Changing a variable" above), then
   the macro/toggle status bar (the triggers and macros: the Events page above).
3. Physics view and editor, save to `.bus` with a backup of the original (done: the
   Physics page and "Changing the vehicle's file values" above).
4. Mirror editor and 5. camera editor (done: "The mirrors" and "The driver's and the
   passengers' cameras" above), 6. hot reload of scripts (done for vehicles and scenery
   objects: "Reloading a vehicle's scripts" above) and of sounds (done: "Reloading
   sounds" above).
7. In-game overlays (wheel forces, centre of gravity, lanes and splines, AI paths, collision
   shapes: done, "Drawings over the world" above; axles, pivots), drawn only when the tool
   asks for them.
8. The run record (done for script variables, triggers, physics and markers, below, with a
   copy to share and the recorded-session viewer in the launcher), then its other events.

The tools drawn in the game need no connection to the launcher. A tool window in the
launcher, if one is built later, gets its data over the launcher-owned local socket of step 1,
which the game opens only in developer mode.

## The run record (format)

A run record is what the inspector read of the chosen object while the **Record** button of
its panel was on, kept as a file to open later as graphs. The game writes it, with the
`omsi-devtools-record` crate, and only in developer mode.

- **Record** starts a record of the chosen object; **Stop** ends it. It goes on with the
  panel closed (the badge reads "Developer mode · REC"), writes nothing while the game is
  paused, and ends by itself with the game or at the size limit. The first snapshot after
  a pause holds every variable again, so what changed while the game stood still is not
  lost; when the player's vehicle becomes another one, that vehicle gets its own `obj`
  line and all its values.
- Recording only reads, as looking does: a recorded run in which no command was applied is
  still a 1:1 comparison run.
- Today a record holds the script variables (numbers and strings) and, for a vehicle, the
  triggers that ran as `ev` lines of kind `trigger`, each followed by the macros its block ran
  as `ev` lines of kind `macro` (the first 64 of a trigger; the record does not say how many
  more there were), and its physics (the `phys` part of a snapshot). The macros the `{frame}`
  blocks run are not written, and `ev` lines of kind `toggle` are in the format but not
  written yet.
- **Physics ten times a second.** A vehicle's physics is in the first snapshot of the
  object and then in one snapshot every 0.1 s of the simulation, whether the Physics page is
  open or not: what the page shows of its motion, less what does not change while it runs
  (what moves it, the physics mode, the mass). Ten times a second keeps an hour of driving
  near 20 MB; a scenery object has none.
- **Markers.** While a record is written, moments worth finding again are written as
  `mark` lines. The kinds, each switched on or off on the Recording page for the run (all on
  by default):
  - **Hard braking** (`hard_brake`): the vehicle slows down against its direction of
    travel at least as hard as the set deceleration (3.0 m/s² by default, 1.5 to 8.0 in
    steps of 0.5), above 3.6 km/h. Once when it starts; again after it eased to half the
    value or the vehicle stopped. The note says the deceleration and the speed.
  - **Skids** (`skid`): the tyres start to slide, spin or lock while the vehicle moves (a
    vehicle on its rigid body, the player's).
  - **Doors** (`doors`): the passenger doors open or close, as the passengers see them (the
    `PAX_Entry/Exit*_Open` variables, or `door_*` for a vehicle without them).
  - **Stops** (`stop`): the player's vehicle reaches the stop of its duty or leaves it,
    with the stop's name.
  - **By hand** (`manual`): the Mark button, numbered in the record.

  The watch reads three numbers of the vehicle's motion every frame of the record (its
  speed, its forward acceleration and whether it skids), not the whole physics reading,
  which the file gets every 0.1 s; reading them changes nothing in the simulation. A switch to another vehicle of the same type starts the watch afresh.

  A marker is written when something starts, not while it lasts, and the first reading of
  a vehicle only sets where things stand (doors open when the record starts are no marker).
  The watch reads only what the record reads already; the choices are not kept for the
  next run.
- One file per recording, next to `game.log`: `run-<date>-<time>.jsonl` (UTC), for instance
  `run-20261122-101500.jsonl`.
- **JSON Lines**: one JSON object a line, its kind in `t`, which comes first.
- **The last 5 records are kept.** The oldest record is removed when a new one starts,
  never while one is written. Other files of the folder are not touched.
- **50 MB at most per file.** A record that reaches the limit ends with the line
  `{"t":"truncated"}`, whose room is always kept free, and takes no more lines. (The text logs
  have their own limit of 30 MB, see [LOGS](LOGS.md).)
- Only a game in developer mode writes it, and only while Record is on. Nothing is sent
  anywhere. The names in it are the content's own (a vehicle's folder and file, its
  variables); the game writes no path of the computer into it, but a string variable holds
  whatever its script put there.
- **Copy to share.** The launcher lists the records under Diagnostics → **Developer**, a
  tab shown only while developer mode is on in the launcher (`depot --dev`, or the
  setting). **Copy to share** writes a copy of a record to the `record-exports` folder next
  to the records (`run-<date>-<time>-shared.jsonl`), each line with the computer's private
  names replaced as in the logs: the user's folder by `USER_FOLDER`, the account's and the
  computer's names (where they are a piece of a path) by `USER_NAME` and `COMPUTER_NAME`,
  and the OMSI 2 folder by `GAME_FOLDER`; the rest of a path stays. Each text of a line
  (keys too) is redacted as it reads, decoded, so a path after a `\n` or `\t` in a text is
  found like any other; the line keeps its order. Lines that are not JSON or not UTF-8 are
  left out. The record itself is not changed, and the copies are not counted among the
  5 records kept. Buttons open the records' and the copies' folders.
- **Viewing a record.** **Open** on a record of that list reads it (on a thread of its own;
  a 50 MB record takes about half a second) and shows it in place of the list, one object at
  a time (a list chooses another when the record holds several):
  - *At cursor*: each value of the object at the cursor, the physics first (speed in km/h,
    forward acceleration, throttle, brake, clutch, steering, steering angle, road grade),
    then the script variables; a value holds until the record writes it again. A click on a
    value graphs it, a second click takes the graph away.
  - Up to three graphs over the whole record, with their lowest and highest value and the
    cursor; a graph keeps its place and colour while others come and go, and a click or a
    drag on a graph moves the cursor.
  - *Markers and events*: the markers, the triggers that ran and the commands applied, by
    time; the one at the cursor is highlighted, and a click moves the cursor to one.
  - *Timeline*: the record from its start, its moments as dots (amber for hard braking and
    skids, green for doors and stops, accent for those by hand, blue for triggers, red for
    commands); dragging moves the cursor, and it goes to a dot when it comes near one.
  - A note when the record is of a run the tools changed (no 1:1 comparison), was cut at the
    size limit, has lines this build could not read (a record cut short by a crash, even
    inside a character, is read up to its last whole line; a line over 1 MB is passed
    over), or its simulation clock went back (a session loaded anew: the times shown run
    on from where they were, so that they only grow).
  - A file over 128 MB is not opened (the game stops its records at 50 MB). A graph breaks
    its line where a value is none.
  - Memory: the viewer keeps 16 bytes for each number the record wrote and, for each text,
    the text and 32 bytes. For a record of the physics and variables with ordinary names
    that is less than the file's size (a full record of 50 MB: under 50 MB); a record of
    one-letter variables that change every frame can take three to five times its size.
    A graph is thinned to its width once, and again only when its value or width changes.

  The viewer only reads the record; **Copy to share** is also at its top.

  What it does not catch: the account's and the computer's names are replaced only where
  they are a piece of a path, so a text a script wrote ("made by <name>") is copied as it
  is; the tab says so, and after a copy it counts the lines that still hold either name, in
  any letter case, to look through. Names written percent-encoded (`%C3%A9`) or in another
  Unicode normal form than the system's are not recognised either.

| Line | Fields | Meaning |
|---|---|---|
| `{"t":"run",...}` | `protocol`, `build`, `started` | the first line: the protocol version and the build the game named in its hello, and when the record started (RFC 3339, UTC) |
| `{"t":"changed",...}` | `frame`, `commands` | the record began in a run the tool had already changed: `commands` were applied by that frame, none of them a line of this record |
| `{"t":"obj",...}` | `frame`, `name` | the object the snapshots after it are of, as the panel names it ("Player's vehicle: MAN_SD200/MAN_SD80.bus"); written when the record starts and when another object is chosen. The snapshot after it holds every variable of the object |
| `{"t":"snap",...}` | `frame`, `sim_s`, `vars`, `phys` | a snapshot: the variables that changed since the previous one, by name (a number or a text; a number that is not finite is `null`), and the physics after the last substep of the frame (see below). `vars` and `phys` are left out when the snapshot has none; a snapshot with neither writes no line |
| `{"t":"ev",...}` | `frame`, `kind`, `name` | a `macro`, `trigger` or `toggle` that fired. For a `trigger`: one asked of the vehicle whose scripts have a block for it, with the frame at whose start the game took it (it ran between the start of the frame before and then); one the vehicle has no block for is not written |
| `{"t":"mark",...}` | `frame`, `sim_s`, `kind`, `note` | a marker: `hard_brake`, `skid`, `doors`, `stop` or `manual`, at that frame and time, with what it says beyond its kind (`"3.4 m/s² at 42 km/h"`, `"open"`, `"reached: Marktplatz"`, `"#1"`) |
| `{"t":"cmd",...}` | `frame`, `cmd` | a command the game applied at that frame: `{"set":<name>,"value":<value>}`, `{"reload":"scripts"}` (the object's scripts compiled again), `{"reload":"sounds"}` (its sounds read again), `{"file_value":<key>,"values":[<numbers>]}`, `{"revert":"file_values"}`, `{"cargo":[[x,y,z,kg],...]}` (the weights the Cargo page leaves in the vehicle, each one's place in the cabin in metres and its weight; an empty list when the last one goes), `{"reload":<file index>}` or `{"subscribe":[<names>]}` |
| `{"t":"truncated"}` | | the last line of a record that reached the limit |

After a `cmd` line the next snapshot holds every variable of the object again, so a value
changed while the game stood still is in it.

The `phys` object of a snapshot, as the Physics page reads it (rounded to a millimetre, a
hundredth of a degree, a thousandth of a m/s):

| Field | Meaning |
|---|---|
| `position` | the model origin in the world, `[x, y, z]`, m |
| `heading_deg`, `pitch_deg`, `bank_deg` | degrees; the heading clockwise from north |
| `speed_ms` | forward speed, m/s |
| `accel` | the body's acceleration without gravity, `[right, forward, up]`, m/s² |
| `steer_deg` | the front wheels' steering angle, degrees, positive to the right |
| `controls` | the driver's inputs: `[throttle, brake, clutch, steering]` |
| `grade_pct`, `skidding` | the road's grade under the body (%) and whether the tyres slide; a vehicle on its rigid body only (`null` for another one) |
| `wheels` | per axle from the front, a pair: its left wheel, then its right one. Each has `rpm`, `suspension_m` (the spring's travel, positive pushed up), and on a rigid body `load_n`, `on_ground` and `tyre` (`grip`, `slip` or `locked`; all three `null` for another vehicle) |
| `joints_deg` | per coupled part, front to back, the angle of its joint with the part before it; empty for a vehicle of one part |

The `phys` object is the protocol's `PhysicsSnapshot` as serde writes it: its field names and
its rounding are on the struct, so the record and the protocol have one layout. A part only
some vehicles have is `null` rather than left out, as the wire format (not self-describing)
cannot leave a field out.

A record with a `cmd` or a `changed` line is of a run the tool changed. Such a run is not a 1:1 comparison
run. CSV for graphs is an export made from a record later; the record is the only source.
