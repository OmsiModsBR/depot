# User guide

How to run Project Depot, drive, use the launcher, install mods. For building
from source see [BUILDING.md](BUILDING.md).
For OpenXR headset setup and controls on Windows, see [VR.md](VR.md).

> Project Depot runs on the content of an **original OMSI 2 installation**. Without one the game does not start.

## Checking an installation

```bash
cargo run --release -p omsi-check -- "/path/to/OMSI 2"
```

This loads every content file in the install with the new loaders and reports what failed.

## Running

```bash
depot --root "C:\path\to\OMSI 2"
```

`--root` is only needed once: the path is remembered, so afterwards the program can be
started with no arguments at all. Without it the installation is looked for in `$OMSI_ROOT`,
next to the program (an `OMSI 2 Original` or `OMSI 2` folder beside Project Depot) and in the
usual Steam locations.

Started without arguments the program opens the launcher (see below). `--menu` shows the
in-game start menu instead, which asks for map, vehicle, time, traffic, passengers, the
timetable, the weather and the date (arrow keys change values, Enter starts, Esc quits).
Everything can also be given on the command line, which then skips both:

| Flag | Meaning |
| --- | --- |
| `--map maps/Grundorf/global.cfg` | map to load |
| `--weather Weather/Schmuddelwetter.owt --date 1989-01-15` | weather, and the date that decides the season |
| `--bus Vehicles/MAN_SD200/MAN_SD80.bus` | player vehicle (`--paint name`, `--hof name`, `--plate "B-AB 1234"`) |
| `--entry N` / `--spawn x,y,heading` | where the vehicle starts |
| `--time HH:MM --date YYYY-MM-DD --weather Weather/x.owt` | time, date, weather |
| `--traffic N --schedule --line 76 --tour 1 --passengers` | AI cars, timetable buses, the player's tour, people at the stops |
| `--radius N` / `--all` | tiles around the start / the whole map |
| `--view-distance M` | how far around the camera the window keeps tiles loaded (m, 1200 by default) |
| `--content-zip mod.zip` | read an archive in place as a content root (repeatable; `OMSI_CONTENT_ZIP` does the same) |
| `--offscreen out.png --cam x,y,z,yaw,pitch --drive secs` | render one frame to a file |
| `--snapshots 7,9,11` / `--follow auto\|bus\|moving\|type:X` | more pictures during a `--drive` run, camera behind an AI vehicle |
| `--riders N --refuel --wash --repair --dirt 0..1` | passengers already aboard, the depot services, how dirty the bus starts |
| `--driver Drivers/OMSI-Fan.odr` | the driver's personnel file; the run is added to it |
| `--drive-keys wasd` | let W/A/S/D drive instead of the arrow keys |
| `--autostart` | put the bus into service before the run (as Shift+U does) |
| `--click x,y[,dx,dy]` | press (and drag) the cockpit switch at that pixel, offscreen |
| `--situation x.osn` | a saved situation |
| `--enhanced` / `--export-glb bus.glb` | the physically based renderer; write the bus as glTF (the launcher's preview) and quit |
| `--launcher` / `--menu` / `--no-menu` | open the launcher (the default without arguments), the in-game menu, or neither |

Keys in the window: **W** throttle, **S** brake, **A**/**D** steering - the arrow keys do the
same - and every vehicle key of `Inputs/keyboard.cfg` works as it does in OMSI: throttle
Shift+Num 8, brake Shift+Num 2, steering Shift+Num 4/6, **E** battery and ignition, **M**
starter, **N**/**R** the automatic, **.** the parking brake. W, S and D are OMSI's wiper,
viewpoint and **D of the automatic gearbox**, so hold shift for those: **Shift+D** selects D.
`--drive-keys arrows` leaves W/A/S/D to OMSI entirely.

To start a stock SD200: **E** (battery - it puts the ignition key in as well), **M** held for a
second (starter), **Shift+D** (drive), **.** (parking brake off), then throttle. **Shift+U** does the
whole start-up by itself (main switch, ignition, starter, gearbox to neutral); `--autostart`
is the same thing for an offscreen run.

**Updates.** There are none inside the program: it does not check for, download or install new
versions (disabled on purpose, see [removed/UPDATER_DISABLED.md](removed/UPDATER_DISABLED.md)).
Settings → General → About shows the version you run and a link to the Releases page, which opens
in your browser only when you click it. Download a new release yourself and unpack it over (or
beside) the old one; mods, content and settings are not touched by that.

**O** switches mouse steering on and off, as in OMSI (OMSI 2's own formula): the cursor's
place across the whole window is the steering from full left to full right lock
(`[inv_min_turnradius]` of the bus), from the middle up to the top edge is the throttle and
down to the bottom edge the brake. Above 10 km/h the same hand movement turns the wheels less
and less (at 50 km/h a fifth as far), so the wheel feels heavier the faster the bus goes; for
the first second after switching it on the wheel and the pedals ease towards the cursor.
Settings → Driving → *Mouse steering sensitivity* makes it more or less sensitive (100 % = OMSI).
Mouse steering works in the driver's, the passenger and the outside view; the wheel follows
the cursor smoothly (a short easing, no steps). With *Smooth mouse steering* off (Settings →
Driving) the wheel and the pedals are where the cursor says at once, as in OMSI.

Two switches there change the steering keys: *Steering linearity* (on by default) turns
the wheel at OMSI's own steady pace (the curvature grows by the same amount every millisecond
the key is held, whatever the bus; off, the keys turn it slower the faster the bus goes), and
*Old Steering* (off by default) is OMSI's wheel that stays where you
leave it - turn it back yourself. **Num 5** (`steering_neutral`) brings the wheel back to the
middle in a straight line, as in OMSI at the pace the keys turn it (never slower than the
wheel comes back by itself). The clutch key works as in OMSI: the pedal goes down at once
and comes up slowly (0.7 per second) when the key is released.

On a force-feedback wheel the bus is felt all the time, not only when it hits something: the
steady road under the tyres and the engine's buzz come up as a tremble that is strongest at
speed and on a wet or snowy road, and the engine's is there even at a standstill, as a real
one is. Settings → Driving turns each of them off or up to four times as strong, and sets how
long a jolt or a scripted shake takes to ease away (off = it stops where it stands, as before).

Left-click a cockpit switch to operate it, hold the button and move the mouse to turn a knob,
or roll the mouse wheel over it (that is the `<event>_drag` OMSI fires); the name of the switch
under the cursor is shown in the HUD.
Right-drag the mouse (or drag with the wheel pressed, OMSI's pan) to look around in any view
(the head turns inside, the camera swings around the bus outside), I/J/K/L does the same from
the keyboard, and Shift+right-drag zooms - this is OMSI's `[altView]` mode, the Camera setting
"Right mouse button turns the view". Switched off, the right button zooms as in OMSI's default
(up: the outside camera backs away, the view inside widens up to the seat's own) and only the
wheel button turns the view; each view keeps its own
direction (turning the outside camera leaves the driver's head where it was), **Space** looks
ahead again in every view (OMSI's `view_reset_all_directions`), Home recentres the view shown
where keyboard.cfg does not make it the ticket desk camera.
The mouse wheel (and **=** / **-**) zooms: outside the camera comes closer,
inside the bus the view narrows, as in OMSI; **Ctrl**+wheel outside narrows the view instead
(a telephoto, the camera stays where it is). F1-F4 driver / passenger / outside / map (free) camera, F5-F8 the destination
sign and roller blind keys as in OMSI, Ctrl+S quick save, F9 write the run into the personnel
file, WASD+QE in the free camera (**Ctrl**+click on the ground there moves the bus to the
nearest street), left click on cockpit elements. Esc opens the game menu: drive the next placed vehicle, place any vehicle of
the installation in front of the camera or beside the bus (on a triple screen and in a headset;
on the plain window this is the Alt bar's **Add vehicle**), couple what stands close behind
the bus and uncouple it again, save the situation or load the quicksave, the next weather, the clock an hour on or back, refuel and wash (only at a
petrol station, as in OMSI), repair (the team needs the map's travel time when the bus stands
in no depot yard), screenshot, timetable, skip the duty's next stop (also **Ctrl+Shift+H**: for a
stop the bus cannot reach or never registers at), the object editor (below), quit. Its *Options* hold
one line a setting under the launcher's headings (Simulation, Display & sound, Driving,
Camera): **Left** and **Right** (or a click on the arrows round the value) step it down and
up, Enter as before; they are kept for the next game. Home is the ticket desk camera and Insert the timetable view (as OMSI's keyboard.cfg binds them), and the
change keys of keyboard.cfg hand out or take back the change. The HUD
shows time, speed, line, next stop, delay and what the workshop just did (and why the bus
stands: the parking brake, low air pressure, a line the date's chrono takes off), and the
controls for the first seconds.

On a duty the game keeps a **journey log** in the content folder's `Journeys` (one text file
a duty, named by the real date and time it began and the line and tour): each trip driven
with its stops, their planned and actual arrival and departure and how far off those were,
and whether the bus came late (over 3 minutes), left early (over 2 minutes, as the personnel
file counts them) or missed a stop. It is written again at every stop, so a crash loses
nothing - what virtual bus companies ask their drivers for.

## The launcher

The launcher is the game's own window (`crates/omsi-app/src/launcher`): `omsi` started
without arguments (or with `--launcher`) opens it. It is drawn with wgpu - no web engine -
flat and dark (neutral greys, one amber accent), every control custom (sliders, switches,
dropdowns, a calendar, a time picker, text fields, segmented buttons), Material Symbols
icons and Roboto (`crates/omsi-ui`). The Drive page shows the chosen bus in a card, as a
picture **drawn by the game's renderer** - its model, paint, materials, reflections and
shadows exactly as in the game, under the light of the chosen time and weather - drawn
again only when something changes; drag on it to turn the bus, scroll to zoom. Its pages:

* **Drive** - three steps: *Bus* (search, liveries, depot file, number plate), *Day & weather*
  (time, date, season, traffic, passengers, timetable buses, autostart, the weather presets that suit the season) and *Map & duty* (the map, start point, line and
  tour - the lines that run on the chosen date - with the roadbook and the IBIS codes, or
  free driving); the summary and **Start the duty** bottom right.
* **Profile** - hours, experience and level, from OMSI's own `.odr` personnel files plus
  the session summaries the game writes to `~/.depot/sessions`.
* **Settings** - everything in `settings.cfg` below, saved as it changes; keys the page
  does not manage are kept as they are. One tab for each thing one comes to change:
  *Graphics* (the quality preset first, the screen, distances and memory), *Driving* (keys,
  mouse, wheel and pedals, with the way to the Controls page), *Camera* (the seat, the views,
  head tracking, VR), *Sound*, *Gameplay* (passengers, traffic, collisions, the clock) and
  *General* (language, the game's interface size, navigator,
  the version and the Releases link, and resetting every setting).
  Head tracking from opentrack's UDP output (port 4242, `head_tracking_port`) listens on this
  computer only (127.0.0.1); the datagrams carry no password. For opentrack on another machine
  write `head_tracking_bind=any` (or one interface's address) in `settings.cfg`.
  (Discord Rich Presence is disabled until Depot has its own Discord application, see
  [removed/DISCORD_DISABLED.md](removed/DISCORD_DISABLED.md).)
* **Controls** - `Inputs/keyboard.cfg`: click a key, press the new one; clashes are red. The
  keys are the game's with *Driving keys: Custom controls* (Settings → Driving); with a ready-made
  layout (W A S D, arrows) those keys drive and win over the list - the page says so, and
  changing a key switches to Custom controls by itself. *Game controllers*: wheels, pedals,
  joysticks and button boxes as in OMSI's `gamectrler.cfg` - a connected device not set up
  yet has **Set up**, and **Set up step by step** finds its axes (turn the wheel left, press
  each pedal); every button of the device is listed (press one to jump to it). On Windows the
  devices are read through DirectInput, as OMSI does, so wheels Windows lists can be
  configured for steering. Force feedback needs a driver that supports constant force:
  parking resistance eases as the bus rolls, with centring and
  feedback from the bus's sideways acceleration, short bumps when the front wheels cross
  an edge, plus the scripts' shaking, `FF_Vib_Amp`. Over the top of that the wheel keeps up
   the road and the engine all the time. Most of it is the road itself, read from how far the
   bus has driven rather than from the clock, so it is felt as the bus's own weight and not as
   a rattle: waves a few metres long, under and over each other, arriving in the same order
   every time the bus covers the same stretch. The rest is the fine grain of the surface, so a
   wet or a snowy road hums louder than dry asphalt without losing that weight. Alongside it
   comes the engine's buzz through the frame, which grows with the revs and with how hard the
   engine is working and stays there at a standstill. It leads on the crankshaft turning (about
   11.7 Hz at idle) with the firing pulses above it (23.3 Hz), which is the band a frame carries
   and a driver hears; above the revs where the frame can no longer carry either, what is left
   is the low rumble of the mass the frame works against. A jolt or a scripted shake eases away
   over the fade time rather than stopping dead, so the wheel never clunks when it lets go.
   Settings → Driving → *Road texture vibration*, *Engine vibration* and *Vibration fade-out*
   set how strong the tremble is (off, normal, or up to 400 %) and how long the fade lasts
   (off, or up to 1.5 s; 0 stops where it stands, as it always did). Both go to 400 % because
   how much of this a wheel can show depends on its motor. A wheel nobody has set up steers with
  its X axis. A wheel that a community controller mapping also makes a gamepad (a
  Logitech G29) is listed once, and *Use this device* switches any device off
  (it is then neither read nor listed as steering); **Remove this device** (clicked twice) takes
  one out of the list, kept so by **Save**. Select a device to adjust *Steering force*
  (centering and resistance) and *Vibration* separately, then press **Save**. The values are stored
  for that device in the content folder's `Inputs/gamectrler.cfg`; restart a running game to use
  the new values. *Force feedback and vibration* in Settings → Driving remains the global on/off switch.
* **Sessions** - the game started from the launcher, with its log and a **Stop** that lets
  it save its run (up to 8 s, and only a stuck game is killed).
* **Mods** - installing mods and archives (see *Mods and the content folder*); only a `.zip` is installed (chosen,
  or dropped on the window), and it is used in place from `Archives`, never unpacked.
* **Timetable** - a map's lines, their tours and trips. Changes stay while you move between
  lines and are saved together (*Save all*); **New line** makes a line, **Repeat** turns a tour
  into a whole day of them (every *n* minutes up to a last departure).
* **Setup** - where the original installation and the game binary are. The OMSI 2 folder may
  be given as a path with quotes, as `Omsi.exe` itself or as a folder inside it; unpacked into
  the OMSI 2 folder itself, Project Depot keeps its own content in an `openOMSI` folder there and
  never writes to the game's.

```bash
scripts\build-windows.cmd   # the game opens the launcher
```

Without a person at it: `OMSI_LAUNCHER_PAGE=drive:2` opens a page (and a Drive step;
`settings:3` or `controls:1` a tab), `OMSI_LAUNCHER_SHOT=secs:file.png` writes a picture,
`OMSI_LAUNCHER_EXIT=secs` closes it,
`OMSI_LAUNCHER_INPUT="t=2 click 412,60; t=3 type 76; t=4 key Enter; t=5 shot a.png"` works
it (logical pixels). The data side is `crates/omsi-launcher-core`:
`depot-launcher --cli lines '{"map":"maps/Grundorf/global.cfg"}'` runs any of its commands
from a terminal - `config`, `maps`, `vehicles`, `weather`, `lines`, `ibis`, `profiles`,
`profile`, `mods`, `modinfo`, `install`, `instances`, `stop`, `log`, `join`, `settings`,
`save_settings`, `keybindings`, `save_keybindings`, `preview`, `args`, `launch`. `lines`
takes a `"date":"YYYY-MM-DD"` as well: the chrono folders active that day add and remove
lines, as in the game, whose default date is 1989-05-30.

## Settings, enhanced graphics, the navigator

### Vehicle physics

The launcher's Settings page, section **Simulation**, card **Vehicle physics**, has a
**Physics** list with two engines:

- **OMSI Classic** (the default): the vehicles behave as they do in OMSI 2, so mods tuned for
  OMSI 2 stand and drive as their authors set them up.
- **Project Depot Physics**: Project Depot's deliberate improvements (listed in
  [physics/depot-model.md](physics/depot-model.md)); mods tuned for OMSI 2 may stand or handle
  differently.

The choice applies to the player's vehicle and to the AI traffic from the next session; the game's
own menu does not change it. A bus whose file has the `[depot_physics]` key (see
[MODDING.md](MODDING.md)) runs Project Depot Physics whenever you drive it, whatever this list
says; the launcher's bus list marks it **DEPOT PHYSICS**. In the game, the menu's **Vehicle**
list shows the engine of the vehicle you drive and why ("Physics: OMSI Classic (setting)"), and
the game log names each vehicle's engine when it appears. The setting is saved in `settings.cfg`
as `physics=classic` or `physics=depot`.

With OMSI Classic, an AI vehicle your bus touches is knocked off its route: it stands fully braked
with its hazard lights on until you clear it with the Alt bar's **Clear the accident** button. If
you drive away and its tile is unloaded first, it disappears and the game tells you that you left
the scene of the accident without calling the police.

`~/.depot/settings.cfg` (written by the launcher's settings page, or by hand) holds
`msaa` (1/2/4/8; a count the GPU cannot do falls back to the next lower one), `anisotropy`
(1..16), `ssao`, `shadows`, `shadow_size`, `shadow_blobs` (the models' `[isshadow]` shadow
meshes, OMSI's flat blob under a vehicle, laid on the road its wheels stand on; off, only the
sun shadow map shades under a vehicle), `navigator`, `ui_opacity` (how much of the interface's backgrounds shows - the navigator's, the
menu's, the timetable's, the plates under the notes - 0.2 to 1, the texts staying solid; 0.85
as designed; `navigator_opacity` in older files),
`navigator_corner` (`bottom-left` default, `bottom-right`, `top-left`, `top-right`),
`nav_ai` (the other AI vehicles as dots on the navigator and the city map; on by default),
`nav_surface` (the map's own surface, icons, names and bus lines when the map brings them, see [MAP_PACKAGE.md](MAP_PACKAGE.md); on by default),
`nav_light` (the light look of the navigator and the city map; off by default),
`nav_follow_view` (on foot the maps show a walker icon, in the free camera F4 a camera icon they are centred on; off by default),
`boarding`, `detail_textures`, `exact_fare`, `enhanced`, `fullscreen`, `vsync`, `volume`
and `drive_keys`, plus `render_scale` (`auto` or a fraction: the picture is drawn smaller
and upscaled; in Vanilla on Windows `auto` is the window's size and the fraction is yours,
with `dx9_upscale` = `bilinear` or `fsr1` choosing how it is brought up), `post_aa` (`fxaa`, the enhanced renderer's, or `off`), `view_distance` (m,
how far the tiles are kept loaded), `texture_memory` (MB - OMSI's `texmemlimit` is read
under that name too; an eighth of the machine's memory when unset), `texture_compression`
(BC1-BC3 on the GPU, on by default), `reflections` (the materials' reflection maps,
`[matl_envmap]` - off, paint, chrome and glass mirror nothing), `led_glow` (0..15: how
bright an LED destination matrix's dots burn in the enhanced picture, 0 = off - they are
the panel's own light, and the glow draws a halo around them), `led_mips` (0..4, 0.05 steps,
1.3 by default: how much of the mip chain an LED matrix is held at - its picture and its
`\S:n` mask are sampled at the level their screen footprint asks for, never coarser than
this. 0 point-samples them, the sharpest dots and the worst shimmer; 1.3 keeps a matrix's
dots a couple of pixels across where the full chain has run them together; 4 is near the
calm of the full chain). The bus's own screens in Enhanced (the IBIS, ticket and
html terminals, the dashboard's LCDs) dim at night as a real dashboard's do, and are never
lifted over their own colour by the eye's adaptation to the dark cab; the gauges' backlight
and the destination LED matrices (`led_glow`) are left as they are. `mouse_sens` (mouse steering,
1 = OMSI's), `mouse_smooth` (0: the mouse's wheel follows the cursor without easing),
`ui_scale` (the size of the game's interface over the picture - its texts,
the menu, the timetable, the navigator and the city map - from 0.5 to 2, 1 by default, on
top of the screen's own scaling; on a window taller than 1080 lines the interface grows with
it as well, up to twice, unless `ui_scale_window` is off; `notes` off hides the notes in the
top left corner; *Options* in the game menu changes it in quarters while driving, Left
and Right), `steering_linear` and `old_steering` (the two steering switches above),
`ff_invert` (force feedback the other way round), `wheel_range` (the wheel's own rotation,
lock to lock, 900° by default) and `wheel_lock` (how far it is turned for the bus's full
lock; 0 = the whole wheel, as OMSI), `fov` (degrees for the views from the bus; 0 = the bus's
own cameras), `head_idle` (0..1, 0 by default: how far the view sways on its own - a head at
rest breathes and shifts its weight, and 0 of it is exactly as OMSI; most of it is seen while
the bus waits at a stop) and `head_idle_pace` (0.5..2: how fast that sway moves, 1 being the
pace it is designed at), `collision_objects` (walls, poles and bridges stop the bus; off is OMSI's `no_collision`
option and is taken from OMSI's options when Project Depot starts the first time), `graphics_api`
(`auto`, `vulkan`, `dx12` on Windows, `gl`: which graphics interface Vanilla+ and Enhanced ask
first - with `auto` Vulkan, then DirectX 12, then OpenGL; Vanilla on Windows draws with
Direct3D 9Ex whatever it says), `ctrl_off` (game controllers switched off
on the Controllers page, by name, separated by `|`) and `language` (`ENG`, `DEU`, `FRA`: the language the HUD names cockpit switches
in). The file also carries a `version`; older files that say
`boarding=pay` because that was the launcher's old default are read as `auto`.

`drive_keys` is a control preset: `simple` (W/S/A/D and the arrow keys drive; the default),
`wasd`, `arrows`, or `omsi` ("Custom controls") - only the layout of `Inputs/keyboard.cfg`
(OMSI's Shift + numpad, or what the Controls page made of it), nothing added. **T** sells the ticket a passenger asks for on a bus without a
ticket printer (the original's `ticket_give` key).

`boarding` is how passengers board: `auto` (default) - they walk to the standing place the
cabin's `[ticket_sale]` names, turn to the driver, put the money down, take their ticket by
themselves after a moment and walk on; `pay` - they wait for the driver to sell the ticket
(the bus's printer, or **T**) and give up after 25 s; `walk` - straight into the saloon,
no cash desk (flat fare / ticket machines). People keep a body's width apart outside.
Who gets on the player's bus: on a duty (a line and tour, or a trip) with a destination on
the display, the people waiting for a stop the trip calls at later - also where the bus's
depot file (`.hof`) names the terminus otherwise than the map's timetable does - and those
whose line record lists the terminus shown; everybody gets off at the trip's last stop. In
free drive the bus takes whom its destination display takes, as a timetable bus: those
whose line record lists the terminus shown, and those without one. With no destination set
(or a "not in service" one) nobody waiting gets on; the riders aboard still get off at their
stops.
`exact_fare=0` makes them overpay so that change is due. Rain and snow stay outside the
player's bus (its `[boundingbox]`), and heavy rain darkens the day enough for the saloon
lights to matter.

`detail_textures` lays procedural (fractal) grain over the ground and the roads up close,
in vanilla and enhanced alike. `graphics=enhanced` (or `--enhanced` for one run) switches to its own
physically based renderer: high-range lighting with energy-conserving diffuse and GGX
reflections (roughness from `[matl_envmap]`), a computed atmosphere that also lights the
scene, contact-hardening sun shadows, aerial perspective and height fog, automatic
exposure, a glow only real highlights produce and a photographic tone curve with FXAA
(`post_aa`); no light shafts or grading.

Its light comes from physics, not from colour settings. The atmosphere is computed for the
moment: Rayleigh scattering, ozone, a boundary layer of aerosol whose amount, particle size
(Ångström exponent) and depth change with the weather, a stratospheric aerosol layer, and
light scattered many times over (Hillaire's method) - which is what gives the blue hour its
depth, the twilight its purple and the sunset its colour, different every evening. Clouds
are lit by the sun as it reaches their own height, so they glow pink after the sun has set
for the street; a veil of high cloud dims the sun and spreads it into a white aureole (a
milky sun, soft pale shadows); a passing cumulus takes the sun away from the street, and
the clouds themselves brighten the sky light. The moon stands where it really is with its
real phase and lights the night through the same atmosphere; the stars show where the sky
is dark enough, and a city's lamps light its own haze and clouds (brightest on an overcast
night). The camera exposes like one: for daylight, part of the way towards the light of the
moment, with a camera's middle-tone contrast; street lamps are bright points with a little
glare in clear air and wide halos in mist and rain.

Inside a vehicle the sky's light comes in only through its glass and its openings. Each
vehicle type is worked out once: how much sky each point of its inside sees through each
pane, by that pane's own texture transparency (a dark tint lets in less than a light
windscreen), and through the doors and windows as the scripts open them. Under an overcast
sky the saloon is then darker than the street, as in a real bus, while a bus with light
windows stays brighter inside than one with dark tinted windows. The result is kept in
`~/.depot/cache/vehicle-sky/`, so a vehicle met before is ready at once; a changed model or
texture is worked out again. `OMSI_VEHICLE_SKY_STRENGTH` (0.15 by default) sets how strongly
the body, seats and roof darken the inside; the glass always counts in full. In the street,
the ground and walls under bus shelters, eaves, awnings and tree crowns get a soft shade from
the sky they hide, worked out from above round the camera so that it does not move with the
view (`sky_map`, which follows the shadows setting; `ssao` only switches the small shade in
corners). Vanilla+ and Vanilla do neither.

Enhanced+ (`graphics=enhanced_plus`, `--enhanced-plus`), the mode that traced rays, was
removed. A settings file that still names it opens in Enhanced, and the argument and the
mode's `OMSI_*` variables are ignored, each with a line in the log.

The graphics mode (`graphics`) is `vanilla`, `vanilla_plus` (the default) or `enhanced`. On
Windows Vanilla is drawn by the Direct3D 9Ex renderer, as close to OMSI 2 as it can: only the
options OMSI 2 has, the Performance section of the launcher's settings, and no graphics API
choice, VR or triple screen (their saved values are kept for the other modes, and the log says
Vanilla opened without them). When Direct3D 9Ex cannot open, the game says why, tells you to
choose Vanilla+ in the launcher, and closes. Vanilla+ and Enhanced draw with wgpu on the
interface `graphics_api` names. A file from before this that says `graphics_api=d3d9` (the
former "DirectX9 (D3D9Ex)" API) opens in Vanilla with `graphics_api=auto`. The launcher's
picture of the bus is drawn as Vanilla+ whatever the mode.

### Graphics options per mode

The graphics mode decides which graphics options the launcher and the in-game menu offer. An
option a mode does not offer keeps its saved value for the other modes; one shown as fixed is
drawn with that value whatever is saved; "only" lists the values the mode offers (a saved value
outside them is drawn as the nearest one). The in-game menu offers only the options that take
effect at once, with the launcher's names and choices; the mode, the graphics API, the preset
and the options marked "next start" are changed in the launcher. This table is printed from the game's own table.

<!-- graphics-options:begin (printed by crates/omsi-cfg/tests/graphics_options.rs) -->
| Setting | Vanilla | Vanilla+ | Enhanced | Takes effect |
|---|---|---|---|---|
| `graphics` | yes | yes | yes | next start |
| `graphics_api` | no | yes | yes | next start |
| `preset` | yes | yes | yes | next start |
| `msaa` | yes | yes | yes | next start |
| `render_scale` | only auto, 1, 0.85, 0.75, 0.67, 0.5 | yes | yes | next start |
| `dx9_upscale` | yes | no | no | at once |
| `anisotropy` | yes | yes | yes | next start |
| `view_distance` | yes | yes | yes | next start |
| `max_obj_dist` | yes | yes | yes | next start |
| `min_obj_size` | yes | yes | yes | next start |
| `shadows` | no | yes | yes | at once |
| `shadow_size` | no | yes | yes | next start |
| `shadow_casters` | no | yes | yes | next start |
| `ssao` | no | yes | yes | at once |
| `sky_map` | no | no | yes | at once |
| `shadow_blobs` | fixed: On | yes | yes | next start |
| `night_brightness` | no | no | yes | at once |
| `reflections` | yes | yes | yes | next start |
| `mirror_size` | only 0, 128, 256, 512 | yes | yes | next start |
| `mirror_refresh` | only off, full | yes | yes | at once |
| `clouds` | fixed: As OMSI 2 | yes | yes | at once |
| `sun_glow` | yes | yes | yes | at once |
| `storm_clouds` | no | no | yes | at once |
| `windy_trees` | fixed: Off | yes | yes | at once |
| `smoke` | yes | yes | yes | next start |
| `smoke_user_only` | yes | yes | yes | next start |
| `smoke_max` | yes | yes | yes | next start |
| `smoke_in_mirrors` | yes | yes | yes | next start |
| `rain_reflections` | yes | no | no | at once |
| `humans_in_rain_reflections` | yes | no | no | at once |
| `fewer_night_lights` | yes | no | no | at once |
| `dx9_glass_rain` | yes | no | no | at once |
| `dx9_coronas` | yes | no | no | at once |
| `dx9_stars` | yes | no | no | at once |
| `dx9_cloud_picture` | yes | no | no | at once |
| `texture_memory` | yes | yes | yes | next start |
| `dx9_texture_limit` | yes | no | no | next start |
| `texture_compression` | yes | yes | yes | next start |
| `detail_textures` | no | yes | yes | at once |
| `led_glow` | no | no | yes | at once |
| `led_mips` | no | no | yes | at once |
| `vr` | no | yes | yes | next start |
| `vr_scale` | no | yes | yes | next start |
| `vr_head_smoothing_ms` | no | yes | yes | next start |
| `vr_mirror_rate` | no | yes | yes | next start |
| `vr_desktop_mirror` | no | yes | yes | next start |
| `triple_screen` | no | yes | yes | at once |
| `triple_span` | no | yes | yes | next start |
| `triple_hud_center` | no | yes | yes | at once |
| `triple_width_mm` | no | yes | yes | at once |
| `triple_distance_mm` | no | yes | yes | at once |
| `triple_bezel_mm` | no | yes | yes | at once |
| `triple_left_angle_deg` | no | yes | yes | at once |
| `triple_right_angle_deg` | no | yes | yes | at once |
| `triple_eye_height_mm` | no | yes | yes | at once |
| `triple_fov_deg` | no | yes | yes | at once |
<!-- graphics-options:end -->

Vanilla, Vanilla+ and Enhanced reflect buses, buildings and scenery in wet road puddles
when `reflections=1`, each using its own lighting. Depth-aware filtering softens the image;
Enhanced also shades shallow rain ripples.
The player's nearby bus and up to three coupled sections use one local geometry capture,
mirrored around the actual road face's height and slope. Its windows are shaded from the
reflected eye, and an open legacy chassis gets a dark underside in that same depth-tested
view. This avoids mixing offset screen-space and geometry projections on the bus.
Other objects use the current frame's colour and a private hit-depth texture that includes
reflective windows. From inside the bus, its own panes let the rays reach the street;
glass tint and rain films attenuate the reflection along with the scene behind them.
Vanilla blends wet-road reflections and fog in the original encoded colour space.
Rain drops refract a separate, full-resolution copy of the current scene, including
its puddle reflections, so wet glass and moving wipers do not feed back into later frames.
Rays run at half resolution, capped at 518400 pixels and 48 steps;
the local bus capture has the same pixel cap and a 60 m distance limit. Dry roads,
snow-covered roads and mirror views skip these passes. Reflections beyond the local road
plane use screen-space rays; objects unavailable to those rays keep the sky reflection.
OpenGL uses the sky reflection too.

On a wet road every vehicle's tyres throw up spray, in all three graphics modes: the player's
bus, the AI cars and buses, other players' buses. Through standing water a wheel throws a fan
of water back and up behind it and a mist that hangs behind the vehicle, drifts with the air
and settles; a road that is only wet through gives a thin haze at speed. It grows with the
square of the speed and with the depth of the puddle (next to nothing at walking pace, a cloud
at 50 km/h), and a bus or a lorry throws more than a car. Some vehicles spray through their own
wheel `[smoke]` driven by `tire_wet_freq`/`tire_wet_live`: the stock AI cars (set by their
`main_AI` scripts) and the stock SD200, SD202 and NL/NG buses, the AI SD84 among them (set by
their `spray.osc`). They get that spray only on a road wet through (`StreetCond` 1), as in
OMSI, and the puddles' spray on top. Spray is thrown
within 100 m of the camera (less of it farther off), at most 1400 puffs at once; none shows
inside the bus the camera is in.

The vanilla look stays the default. The navigator (`crates/omsi-app/src/hud/implementation/nav/`) sits in a corner of the screen (lower
left by default), after the Route Advisor of Euro Truck Simulator 2: small, dark and half
transparent, a tilted 3D map that turns with the bus and zooms out with speed - the roads
of the lane network, the trip's route with arrows along it, coloured stretch by stretch by
how busy the road is (blue empty, green light, yellow busy, red heavy, dark red jammed; it
changes as the traffic does), the stops ahead, the other vehicles as blue dots, the next
turn with its distance and the street it turns into, and the street the bus is on. It
routes on the whole map's road network, read from the tile files in the background at the
start, so the way shows however far the route or the next stop is from the loaded tiles.
From the depot it leads at once to the next stop (never past it onto a later
part of the route); leave the route and it is recalculated after two seconds (Dijkstra
over the lanes, back onto the route ahead). A duty begins with the first trip of the tour
whose first stop the bus can still reach before it leaves - not with the trip under way
at the start time, which put the driver late and halfway along the line. Above the map the speed with the limit, the line and the time;
below it the next stop, its distance, the time to it, its planned time and whether the bus
is early or late - in English, German, French or Russian (`language`). A click on the navigator (or **Shift+M**) opens the city map: a large window over the game
with the whole map from above - every road with its street name (read from the map's
street name signs), the trip's route by traffic with arrows, its stops with their times,
the bus and the traffic; drag to move, the wheel zooms, the buttons centre on the bus and
zoom, Escape or a click outside closes it. **Shift+N** cycles
map → map with the schedule of the next stops → off (N alone is the gearbox's neutral);
`OMSI_DEBUG_NAV=1` logs it.
**Z / X / C** are the indicators. Controls also offers **Indicator left (toggle)** and
**Indicator right (toggle)** for keyboard keys or wheel buttons such as shift paddles.
They start unbound: one press turns that side on, another turns it off, and pressing the
other side switches direction. A script's automatic cancellation is respected.
**Shift + 1**, **Shift + 2**, … open or close a door, front
to back: a bus like the SD200/SD202/EN92 with one two-leaf front door and a combined
aft/stop-brake-release door answers to Shift+1/2/3, a low-floor mod with three or four
independent doors (the O530 Facelift) to Shift+1 through Shift+4/5 - whatever
`bus_doorfront<n>` triggers the bus's own script defines, `bus_dooraft` last (the HUD's
control reminder says how many).

In Settings → Camera, **Driver's view turns with the steering** smoothly turns the driver's
view into the steering direction, independently of the bus's head-motion simulation.
**Steering view angle** sets the full-lock rotation (0–60°, default 30°), and **Steering
view response** sets the smoothing time (50–1000 ms, default 250 ms; larger values follow
more slowly). Manual looking remains available. The automatic turn is suppressed while
VR or an active head tracker controls the view. It is off by default.

Under **Seat position**, **Head pitch** adjusts the driver's neutral view angle up or down
(-45° to +45°). It applies to the driver's view with any display setup, not just triple
screens, and is included when taking offscreen screenshots. Manual looking and head tracking
remain relative to this setting; **Reset the seat position** resets it along with the seat
offsets. The seat set in the game menu is kept for each bus on its own (`seats.cfg` in the
`.depot` folder): fitted to one bus, the others keep the views their `.bus` files give
(or the seat of the launcher's settings, for a bus never fitted), and resetting it puts
that bus's views back as its file has them.

In Settings → Camera, **Right stick turns the view** switches automatic gamepad
camera movement on or off. It is on by default. Switch it off to keep using the
Xbox controller for steering and pedals without the right stick moving the camera.
The choice is saved as `right_stick_look=0` (off) or `right_stick_look=1` (on) in
`settings.cfg`. Explicitly assigned look axes and camera buttons continue to work.

## Mods and the content folder

The folder of the game binary (`dist\windows` in a build) is laid out like an OMSI 2
installation - `Vehicles`, `maps`, `Sceneryobjects`, `Splines`, `Texture`, `Fonts`,
`Plugins`, `TicketPacks`, `Drivers`, `Weather`, … - and is searched *before* the original
folder (`omsi_cfg::content_roots`): whatever a mod puts there is found exactly as if it had
been copied into OMSI 2, and a file of the same name replaces the stock one. The original
installation is never written to. `OMSI_CONTENT=/some/dir` moves the content folder.

Depot files can also be placed in a top-level `HOFs/` folder. Every vehicle can use those
`.hof` files without keeping a separate copy in each `Vehicles/<bus>/` folder. If a
vehicle folder and `HOFs/` contain the same file name, the vehicle's own copy takes
priority (the launcher's depot list shows the shared ones after the bus's own).

Installing a mod: the launcher's **Mods** page installs a mod's **`.zip`**: its
**Choose a .zip file** button opens the system's file picker (Explorer), a
`.zip` can be dropped on the window, or put into `Mods/` in the content folder (the page
lists what is in it). The launcher works out what is in it and installs it in place (see
below). **Loose folders are never installed by the launcher**: the page's *Loose files*
part opens the two folders to copy them into by hand, the original OMSI 2 folder (the mod
then works in OMSI 2 and in the Depot) or the Depot's content folder (the Depot only). A
folder in `Mods/`, or one dropped on the window, is left where it is.

From a shell, `depot-launcher --cli install '{"path":"/path/to/mod.zip"}'` installs a
`.zip`, and `--cli mods` installs the `.zip` files in `Mods/`, as the page does (`--cli poll`
with `watch` likewise). `--cli install` refuses a folder too. **`.rar` and `.7z` archives are
not supported** (unpack them with your own tool and copy the folder by hand), and **a `.zip`
is never unpacked by the launcher**. An installation is a background job: the `.zip`'s table
of contents becomes a plan, the disk is checked for room, the archive is put into place in one
step, and it can be cancelled and cleaned up at any point. A pack an older version kept aside
in `Mods/waiting` (a repaint for a bus that was not installed) is a folder: it is not
installed from there, copy it by hand once the bus is installed.

A `.zip` is **used in place**, and only that way: a `.zip` laid out like OMSI 2 is put into the
content folder's `Archives/` (hard-linked when it is on the same disk, moved from the
`Mods/` inbox, else copied after a free-space check) and read by the game without
unpacking (`omsi_cfg::vfs` mounts every archive there, as well as `--content-zip` and
`OMSI_CONTENT_ZIP`). A `.zip` whose folders are not where the game looks for them (a lone bus
folder, say) is refused; unpack it yourself and copy the folder by hand. The `mode` of
`--cli install '{"path":…,"mode":…}'` is accepted but no longer changes anything, and
`--cli modinfo '{"path":…}'` shows what the launcher would do. The launcher's lists see the maps
and buses inside the archives.

## Season and weather

The season follows the start's date, as in the original: the game picks the map's seasonal
texture folder from the date (the map's season table), and the launcher's weather list only
offers what fits the date's season: snowfall and frost only in winter, no cold presets in
summer.

Weather presets (`Weather/*.owt`) change the light: overcast takes the sun away, rain and
fog thicken the air, a snow preset puts any map into its winter textures with snow cover.

**Natural weather** (no weather chosen, or `--weather natural`) is a physical weather
model instead of one fixed state: a column of the atmosphere over the map that runs with
the clock. Highs and lows pass through (falling pressure brings rising air: first a veil of
cirrus, then a grey deck, then rain; behind a low the air sinks and clears); the sun warms
the ground through the clouds and the ground cools by radiation at night (far more under a
clear sky); the day's heat mixes the air up from the ground, and where it reaches the
condensation level cumulus forms, to dissolve again in the evening; a calm clear night
cools the air to its dew point and leaves fog that the morning sun burns off; rain washes
the dust out of the air and a still high collects it, and humid air swells it into a milky
haze. So one day is grey from morning to night, the next opens up after a foggy morning,
an afternoon brings showers and a clear blue evening follows - each following from the day
before (the model starts three days back), with the season's and the latitude's climate.
It sets everything a weather sets - visibility, wind, temperature, rain or snow, the wet
road - for every graphics mode; Enhanced also takes its cloud amounts and its air. `OMSI_DAY_AIR=haze,angstrom[,height,strat]` fixes the air for comparisons.

## Radio

OMSI plays no music itself: a bus's radio only sets variables that radio plugins turn into
sound. Project Depot plays internet radio for them, with no plugin needed.

**Which buses.** Every bus whose radio sets `Snd_Radio` (the cassette player of the stock
SD200/SD202/NL and of many mods: it plays the first station) or `SndExt_Radio` (the radios
made for the Sound Extension plugin: station button *n* plays the *n*-th station, the volume
knob `SndVol_Radio` sets how loud). Switch the radio on in the cockpit as in OMSI; the
screen says which station plays and the song when the stream names it.

**Which station addresses play.** Only `https://` addresses of public hosts (also for the
playlists and redirects a station names). Addresses of this computer or the local network
(`localhost`, `127.x`, `10.x`, `192.168.x`, `169.254.x`, `.local` names, ...) and addresses with
`user:password@` are refused, because a map's `radio.cfg` could otherwise make the game talk to
your router or local services; the radio display says "blocked: ..." and `game.log` the reason.
Plain `http://` stations are refused too unless you start the game with `OMSI_RADIO_ALLOW_HTTP=1`
(the private ranges stay blocked even then).

**Your stations.** `~/.depot/radio.cfg` (on Windows `C:\Users\<you>\.depot\radio.cfg`)
is written with a few stations the first time the game starts. One station a line, the
first line on the first button:

```
volume = 0.7
Radiozurnal = https://rozhlas.stream/radiozurnal.mp3
Evropa 2 = https://ice.actve.net/fm-evropa2-128
My playlist = https://example.org/station.m3u
```

A station is an MP3, AAC or Ogg stream, or an `.m3u` / `.pls` playlist that points to one.
The address is the one a media player opens - on the station's website, or in a directory
such as radio-browser.info. Streams in HE-AAC with a program config element (some `.aacp`
stations) cannot be played. `volume` (0..1) is the radio's loudness on top of the knob.
The file is read when the game starts. The launcher's Settings → Sound → *Radio stations*
edits the same list: a name and an address a station, the bin removes one, *Add a station*
adds one, saved at once (the file's comments, `volume` and frequencies stay as they are).

**Stations of a radio plugin.** Stations already set up for an OMSI radio plugin (SuperRadio
and the like) are taken over: every line with an http(s) address in the text files under
`plugins` is a station, after those of `radio.cfg`.

**Shift+R** moves the whole list one station on, so that the buttons reach the stations
behind the first ones.

**A map's stations.** A map may bring a `radio.cfg` of its own beside its `global.cfg`: its
stations come first on the buttons while you drive on that map, yours after them. It may
also name the frequency each station is on at places of the map - see
[Modding: Radio](MODDING.md#radio-a-maps-stations-and-a-buss-display).

**The radio's display.** A radio with a text display shows the station and the song,
running through its line where they do not fit (ten characters on Dmitrij's "Magnitola" of
P3ta's SOR buses and its kin, whose first line then shows the map's frequency for the
place, e.g. `94.6 MHz`). Without stations, or with the radio off, a display shows its own texts.

**When nothing plays.** `~/.depot/game.log` says what happened:
`radio: 23 stations` (the list), `radio: station 1 Radiozurnal (https://…)` (a button
pressed), then `Radio 1: Radiozurnal - buffering …` and the song, or `no signal (…)` with
the reason - mostly an address that is not a stream or a station that is down. No `radio:
station` line at all means the bus's radio sets neither variable.

## Performance

`OMSI_PROFILE=1 … --exit-after N` prints the frame split (render, mirrors, traffic, people,
scripted objects), counts frames over 50 ms and logs the GPU and CPU memory by kind
every ten seconds; the per-draw buffers are updated in contiguous runs and appended to as
cars and people spawn (no full rebuild), everything behind the fog is culled, culling runs
on all cores, the main pass is recorded as render bundles on helper threads, and the AI
scripts run in parallel. Spandau with traffic, passengers and a storm: 14 → 69 fps on an
M4, no frame over 50 ms after start-up.

Big maps are kept within memory by compressed textures, a texture budget
(`texture_memory`), a timetable fleet read ahead and trimmed again, and tiles that give
everything back when they unload: Ahlheim V5 at its main station with traffic, passengers
and the timetable peaks at 1.93 GB instead of 8.75 GB (see `docs/ARCHITECTURE.md`,
*Memory*). The game's log is `~/.depot/game.log` (the launcher's `launcher.log`
beside it), and the first line of both is the build they were made from.

## Object editor

A small part of what OMSI's map editor does, inside the game: **Ctrl+Shift+E** (or *Object
editor* in the game menu) turns it on. **Enter** picks the scenery object nearest the middle
of the view (a magenta glow marks it), **Tab** the next nearest; **I/K/J/L** move it forward,
back, left and right as the camera faces, **U/O** lower and raise it, **N/M** turn it (half a
metre and five degrees a press, a tenth with Shift); **Delete** deletes it (again: back),
**Backspace** undoes everything done to it, **Ctrl+S** saves and **Esc** leaves the editor.
Saving writes each changed tile as a copy into the content folder's map folder
(`<content>/maps/<map>/tile_x_y.map`), which the game reads before the installation - the
original map is never written; delete the copy to have the original back. Only a tile's own
`[object]` records can be edited: splines, the ground, spline rows, new objects and the
timetable are not part of it.

## Mirror panels

Copies of the bus's mirrors can be laid over the picture, so that the street behind is in
view without looking at the glass. In the cab **Ctrl+M** shows or hides them (the first time a
panel appears for each bus); **Ctrl+Shift+M** starts and ends their editor. The panels are only
pictures until the editor is on, so the mouse and the keys work as always. A panel shows its
mirror as the glass in the bus's model does, however that glass lays the picture on (turned over,
or on its side). In the editor each
panel has a yellow frame, and:

* the left button drags a panel, the wheel over it makes it taller or shorter and **Shift+wheel**
  wider or narrower; **[** and **]** make the panel under the cursor narrower and wider, **;**
  and **'** shorter and taller (held, they repeat);
* the arrows turn the mirror of the panel under the cursor (as Ctrl+Alt+arrows turns the one
  the driver looks at), **Alt+arrows** shift it across and up and **Page Up/Down** forward and
  back, **-** and **+** narrow and widen its field of view; **R** puts that mirror back as the
  bus has it and **Shift+R** every mirror (turns, shifts and fields of view are kept per bus in
  `mirrors.cfg`);
* **Insert** adds a panel (the main side mirrors first, then the others the bus has), **Delete**
  takes the one under the cursor away and **C** shows another mirror in it;
* **Esc** (or Ctrl+Shift+M again) ends the editor and keeps the layout.

A new panel has the shape of the mirror's glass in the model. The layout is kept per bus in
`~/.depot/mirror_hud.cfg`. The setting `mirror_hud` (0 off, 1 the right mirror, 2 the left,
3 both) gives a bus with no layout of its own its first panels. The panels need the mirrors
themselves to be drawn (`mirror_size` not 0); they are redrawn at the rate `mirror_refresh`
sets, also when the glass is not in the view.

## Debug and test switches

Environment variables, all off unless set. The useful ones:

| Variable | What it does |
| --- | --- |
| `OMSI_PROFILE=1`, `OMSI_GPU_TIMERS`, `OMSI_DEBUG_DRAWS` | frame split and memory, per-pass GPU times, draw and changed-instance counts |
| `OMSI_MIRROR_HUD=n` | offscreen: lay the mirror panels (`mirror_hud` 1..3) over the picture |
| `OMSI_SEED=n` | repeat a session: the scripts' `random` and the cars on the parking spaces are seeded per session (the log says which seed) |
| `OMSI_INPUT="t=3 move x,y; t=3.2 press; t=4 key F3; …"` | drive the real window handlers (mouse, keys, `look`/`turn`) from a script |
| `OMSI_CHURN=x,y` | offscreen check of tile streaming: load the tiles around that far point, unload the start area, unload the far tiles and load the start area again, so the picture is drawn from recycled GPU slots |
| `OMSI_HIDE_WINDOW=from,to` | pretend the window is hidden for those seconds |
| `OMSI_TEXTURE_MEMORY=MB`, `OMSI_BUDGET_FROM=x,y[,MB]` | the texture budget, and meeting it from somewhere else first |
| `OMSI_FLEET_IDLE=s`, `OMSI_FLEET_AHEAD=min` | how long an unused vehicle set is kept, how far ahead the fleet is read |
| `OMSI_NO_BC=1`, `OMSI_NO_TEXCOMPRESS=1`, `OMSI_KEEP_ALLOCATOR=1` | textures as RGBA, no compression of loose pictures, no allocator restart |
| `OMSI_NO_SHADOWS`, `OMSI_NO_CORONAS`, `OMSI_NO_ENVMAP`, `OMSI_NO_BUMP`, `OMSI_NO_CULL`, `OMSI_ENV_PHOTO=0` | leave one part of the picture out for an A/B |
| `OMSI_NO_SURF=1` | roads without the bumps of their textures' `.surf` maps (A/B) |
| `OMSI_NO_PUDDLE_REFLECTIONS=1` | leave wet-road scene reflections out for a screenshot or performance comparison |
| `OMSI_NO_SPRAY=1` | leave the tyres' spray on wet roads out (A/B); `OMSI_DEBUG_RAIN=1` logs how many tyres throw water |
| `OMSI_DEBUG_ENHANCED`, `OMSI_DEBUG_SKY`, `OMSI_DEBUG_EXPOSURE`, `OMSI_METER=…` | the enhanced renderer's lamps, sky, adaptation and metering |
| `OMSI_DEBUG_TRAFFIC`, `OMSI_DEBUG_PAX`, `OMSI_DEBUG_PHYSICS`, `OMSI_DEBUG_IBIS`, `OMSI_DEBUG_VARS=a,b` | why a car, a passenger, a wheel, an IBIS or a script variable does what it does |
| `OMSI_CHECK_ROADS=1`, `OMSI_ROAD_PHOTO=1`, `OMSI_CHECK_ENTRIES=1` | walk the lanes as a bus wheel, photograph the carriageway from above, check every entry point |
| `OMSI_CONTENT=/dir`, `OMSI_CONTENT_ZIP=a.zip:b.zip`, `OMSI_ROOT=/dir` | where the content folder, the archives and the original installation are |
| `OMSI_DEBUG_CONES`, `OMSI_NO_LIGHT_MAP`, `OMSI_DEBUG_LIGHT_GRID` | the lamps' fog cones and halos, the tiles' night light maps left out, lights a full grid cell leaves out |
| `OMSI_PARKED_PULL_OUT=p` | the chance per population pass (about 2 s) that a parked car drives off (0.035 by default), with a log of why one does not |
| `OMSI_BACKEND=vulkan\|dx12\|gl` | the graphics interface to ask first (the log lists every adapter each one offers) |
| `OMSI_GPU_LIMITS=default\|downlevel` | pretend the graphics card can only do this much (tests of old cards) |
| `OMSI_GPU_ARRAYS=textures\|nostorage` | read the scene's arrays from textures, as on OpenGL chips without storage buffers in the vertex shader (or without any: no per-pixel lamp light) - tests of old cards |
| `OMSI_GL_TEXTURE_UNITS=1` | with `OMSI_GPU_ARRAYS`, keep to the sixteen texture units OpenGL has there, as such a chip does: the enhanced graphics are left out (vanilla+ is drawn) |
| `OMSI_RENDER_OCCLUDED=1` | draw even while the window is hidden (tests) |
| `OMSI_CHECK_OBSTACLES=1` | offscreen: drive every lane as a bus and list the objects that would stop it |
| `OMSI_DEBUG_REPEATERS=1` | list the spline object rows whose start the map and the spline chain disagree about |
| `OMSI_TRACE_STEER=file.csv` | write mouse steering, frame by frame (cursor, target, wheel, speed) |

`OMSI_MUTE` is a test switch; the rest are
listed in [ENVIRONMENT.md](ENVIRONMENT.md), made from the register in `omsi_cfg::flags`.

## Platform

Project Depot is built and supported for Windows x64 only (see the [README](../README.md#download)).
Paths are resolved case-insensitively so Windows-style `\` references in mods work; settings live under
`%USERPROFILE%`. Stopping a game from the launcher uses `WM_CLOSE`.
