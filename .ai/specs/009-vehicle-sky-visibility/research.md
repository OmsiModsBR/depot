# Research: Sky light inside vehicles in Enhanced

Code read at `main` 45d44c2. Paths are relative to `crates/`.

## R-1 Technique: a baked sky visibility volume per vehicle type

**Decision**: For each vehicle type (each section of an articulated vehicle is its own type), bake
on the CPU, once, a 3D grid round the vehicle's resting shape. Each cell stores:

- `v`: the cosine-free share of the sphere of directions the cell sees open (0..1), after the
  vehicle's blocking set (R-3), glass counting by its transmission;
- `b`: the bent direction, the average of the open directions (unit vector, vehicle frame).

The shader turns them into sky light with the usual "bent normal and visibility" approximation:
the sky and ground irradiance of the existing harmonics evaluated along a direction between the
surface normal and `b`, times a visibility factor from `v` and the angle between `n` and `b`. It
replaces `mix(sh_irradiance(n), cab_e * CAB_AMBIENT, 0.6 * in_cab)` in
`omsi-render/src/modes/enhanced/shaders/enhanced.wgsl:1064`.

**Rationale**: It is the standard real-time way to occlude a large-scale ambient light by static
geometry (irradiance and visibility volumes, bent normals: Landis 2002; "ambient aperture" and
bent-cone techniques used in shipped engines). The vehicle body is rigid at rest, so it can be
baked once and reused for every instance; it moves with the vehicle by its transform. It needs no
per-model tuning and no rule about where the cab is (principle III and the maintainer's
2026-11-20 decision).

**Alternatives considered**:
- *Per-vertex baked visibility*: no grid lookups, but passengers, drivers and loose objects inside
  get nothing, and meshes shared between vehicle types would need per-type copies.
- *Screen-space only (larger SSAO or GTAO)*: cannot see the roof when looking at the floor (the
  roof is behind the camera or off screen); the inside of a bus is exactly the case it fails.
- *Ray-traced sky occlusion*: no ray tracing (maintainer, 2026-11-08).
- *Keep the cab rule with a smaller factor*: fixes the brightness but keeps a geometry heuristic.

## R-2 Grid layout and resolution

**Decision**: Axis-aligned grid in the vehicle's frame over the bounding box of its blocking set,
grown by 0.5 m on every side, with cells of 0.20 m (a 12 m bus is about 65 × 17 × 19 cells, about
21 000 cells). If a type would need more than 65 536 cells (long trains), the cell grows until it
fits (edge case "bigger than the limit"). Values outside the grid are "open": `v = 1`, `b = n`.

**Rationale**: 0.2 m resolves seat rows, the space under seats and the window band. The 0.5 m
margin covers wheel arches and the parts of the body near the box faces. 21 000 cells × 4 bytes =
84 KB per type.

**Alternatives**: 0.1 m (8× memory and bake time for little visible gain, since the ambient light
varies slowly); 0.3 m (window band smeared into the roof).

## R-3 Blocking set = the sun shadow casters

**Decision**: A ray is blocked or dimmed by exactly what `omsi-render/src/renderer/lists.rs`
`shadow_caster` says casts a sun shadow:

- `Solid` blocks;
- `CutOut` blocks or lets through by the alpha test at the point the ray crosses it (the hit's
  texture coordinates; the transmap's alpha where the slot has one; `alpha >= 0.5` blocks), as the
  shadow pass does per pixel: a body whose windows are cut out of its own texture by a transmap
  lets the sky through its window openings only;
- `Glass` lets through `1 - a × (1 - lum(tint))` of the light: the brightness of the transmission
  `fs_shadow_glass` writes per pixel (`mix(1, tint, a)`). `a` is the texture's alpha **at the point
  the ray crosses the pane** (the hit's texture coordinates, from the triangle's barycentric
  coordinates, read from a CPU copy of the texture at the mip level that matches the cell size, the
  transmap's alpha where the slot has one) times the material's alpha, and `tint` the texel colour
  times the material colour. A windscreen lighter than the side windows, a dark tinted band or a
  sticker on a pane each let through their own share (maintainer, Q3 of 2026-12-06; FR-015). Only
  the brightness of the tint counts, not its colour (spec assumption);
- if a glass or cut-out slot's texture cannot be read, only the material's alpha and the slot's
  shadow class decide (a cut-out slot then blocks as the shadow pass's fallback does, glass passes
  `1 - material alpha`), and the error is logged; nothing is invented (principle III);
- a slot drawn without the depth check casts nothing and does not block the sky either.

The option `omsi_shadow_casters` (only `[shadow]` meshes cast) applies the same way.

**Rationale**: FR-002. One definition for "what blocks light" means the sun patches and the sky
light agree: a window that lets the sun in lets the sky in.

## R-4 Bake: rays against the existing triangle tree

**Decision**: Use `omsi-geometry::TriTree` (already used for cockpit mouse rays) over the merged
blocking meshes in the vehicle frame. Per cell, 96 directions on a spherical Fibonacci set,
rotated per cell by a fixed hash (no visible banding after trilinear filtering). Each ray walks the
tree and multiplies the transmissions of the glass it crosses until it leaves the grid or meets a
blocker. Cells whose centre lies inside a closed solid (no direction reaches out and the cell is
surrounded by back faces) are marked "inside solid" and take the average of their open
neighbours, so trilinear filtering at surfaces does not pull in black.

The bake runs on the worker pool (rayon), one type at a time.

**Estimate**: 21 000 cells × 96 rays ≈ 2 million rays; at 1 to 3 µs per ray on a tree of 30 000
triangles that is 2 to 6 CPU-seconds, about 0.3 to 0.8 s of wall time on 8 threads. The player's
vehicle is ready before its first frame (FR-008, SC-005); see R-9 for the cache.

**Alternatives**: GPU bake (a compute pass with ray marching against a voxelised copy): faster,
but a second code path, and the CPU tree already exists and is tested.

## R-5 Articulated vehicles: the open end at the joint

**Decision**: Each section is baked alone. A ray that leaves the grid through the section's
coupling face (the plane at the `[coupling_front]` / `[coupling_back]` point, within the body's
cross-section) counts as meeting the neighbouring section's inside: it is blocked and carries the
neighbour's mean inside visibility (a scalar baked per type, R-6). The bellows mesh, which belongs
to one of the sections, blocks as any other mesh.

**Rationale**: US1 scenario 6. Baking each section with its neighbour posed at rest would bind a
type's bake to the vehicle it is coupled to.

## R-6 Light thrown back inside (FR-003)

**Decision**: A one-number-per-direction enclosure model, baked per type:

- `A_in`: area of the inside surfaces (triangles of the blocking set whose cell is mostly closed,
  mean `v` below 0.5, facing an open-ish cell);
- `rho`: area-weighted mean diffuse reflectance of those triangles, from their textures' mean
  colour (decoded with the sRGB curve) times the material's diffuse colour; a triangle whose
  texture could not be read is left out of the average (logged), never given an invented value;
- `G(s)`: for 64 sun directions `s` in the vehicle frame, the sunlight entering per unit of sun
  irradiance: the sum over glass sample points of area × transmission × `max(0, n·s)` for which
  the ray inwards along `s` hits an inside surface (not another pane straight away);
- `S`: the sky light entering, the inside surfaces' mean `v`.

At draw time, per vehicle: `E_bounce = rho / (1 - rho) × (G(s) × E_sun / A_in + S × E_sky_mean)`,
added evenly to the inside surfaces, weighted by `(1 - v)` so open surfaces do not get it twice.
`E_sun` already holds the clouds' shade at the vehicle (spec 005); `E_sky_mean` is the sky
harmonics' mean.

**Rationale**: It is the classic enclosure (integrating-sphere) estimate of interreflection,
with every number taken from the model, and it covers the sun patches lighting the saloon by day
(US1 scenario 4) without a light-transport solver.

**Alternatives**: per-cell bounce baked with a fixed sky (wrong under a moving sun); screen-space
GI (not stable inside a bus, P3 of the 2026-11-12 study).

## R-7 How a fragment finds its volume

**Decision**: Every instance that belongs to a vehicle carries the index of that vehicle's volume
record (or none). The record holds the world-to-grid transform of the vehicle body (refreshed each
frame for moving vehicles, from the body's pose, pitch and roll included), the grid size, the
cell offset into the shared cell buffer and the bounce term of R-6. Riders and the driver (the
people the vehicle carries) get the record of the vehicle they are in, from the passenger
system's `inside` link; for the player's vehicle this is part of phase P1, for every other
vehicle of P2.

Where the index lives: `inst_params` (two vec4 per draw entry, shared with Vanilla+) is NOT
changed. The `vehicle_sky` buffer itself holds a per-entry table: one `u32` per draw entry (the
record index or `0xFFFFFFFF`), written each frame with the instance data, so Vanilla+'s layout and
pipelines stay as they are (FR-012).

Animated parts keep their own model matrix; the record is the body's, so an opening door samples
the grid where the door is (open sky outside the body, as the edge cases say).

## R-8 GPU storage, not a texture

**Decision**: One read-only storage buffer for all records and cells (records first, cells as
packed `u32`: `v` 8 bits, `b` octahedral 2 × 8 bits, 8 bits spare), trilinear filtering done in
the shader with 8 loads. Group 0 gains one storage binding.

**Rationale**: The scene shader's sampled textures are at their limit (`gpu/caps.rs`:
`CLOUD_SHADE_SAMPLED_TEXTURES = 18`, above the WebGPU default of 16). The fragment stage already
reads storage buffers (`lights`, `grid`); Enhanced is only built where storage buffers work
(`ArrayPath::Storage`), so no texture fallback is needed. Devices without it draw Vanilla+.

**Alternatives**: a 3D texture atlas (one more sampled texture: over the budget on some cards).

## R-9 When the bake runs, and the cache

**Decision**: Every baked volume is written to a disk cache in the user's Depot folder
(`<depot user dir>/cache/vehicle-sky/`), one file per vehicle type and set of resolved glass and inside textures (a repaint that
changes a window texture is its own entry, FR-008), keyed by a hash of every file the bake reads
(the model.cfg, its meshes, the resolved glass, cut-out and inside textures, the `.bus` coupling
lines) and of the bake version (maintainer, Q2 of 2026-12-06; FR-014). On load:

- the player's vehicle: read from the cache, else baked before its first frame and written;
- AI and parked vehicle types: read from the cache together with their meshes
  (`VehiclePrefetch`, already on the worker pool), else baked on the worker pool; their instances
  use no record (FR-009) until it is ready.

So a type met in an earlier session costs a file read (about 84 KB), no rays, while the game runs.
A file whose header, size or checksum does not match is deleted and rebuilt (principle IV). The
cache lands in phase P3, after P2 bakes every vehicle.

## R-10 What is removed (FR-004)

In `enhanced.wgsl`: `CAB_AMBIENT`, `cab_e`, the `0.6 * in_cab` mix, and
`ao = mix(ao, 1.0 - (1.0 - ao) * 0.35, in_cab)`. The misted-glass veil (`lit_cabin`, line ~570)
uses the volume's light instead of `cab_e`. `weather_outside_n` stays: it decides rain and snow,
for Vanilla+ as well. `in_cab` remains only where it feeds weather terms, if any; otherwise it goes
(principle X).

## R-11 Large-scale scene occlusion (US3)

**Decision**: Replace the Enhanced use of the SSAO pass by a horizon-based ambient occlusion with
bent normals (GTAO, Jimenez et al. 2016) at half resolution, with a world-space radius of up to
4 m that shrinks near the camera, temporal-free (no TAA in Depot) with the existing depth-aware
blur. The Vanilla+ SSAO stays as it is (FR-012). This is phase P4 and can be split into its own
specification if the maintainer prefers (candidate question (a)).

**Rationale**: Under a shelter roof the roof is usually on screen when the ground under it is;
GTAO's horizon search reaches it at a few metres. Bent normals feed the same sky lookup as R-1.

## R-12 Performance (principle VII, SC-005, SC-006)

- Shader: vehicle fragments only, 8 storage loads and a few ALU per pixel; expected well under
  0.1 ms at 1080p for a full-screen cab view. Measured in phase P1 on lavapipe (relative) and in
  the maintainer's scene.
- Memory: about 84 KB per vehicle type; 40 types on a busy map is about 3.4 MB.
- Loading: player vehicle bake 0.3 to 0.8 s estimated; gate 0.5 s (SC-005). If over, the gate is
  met with the disk cache or a coarser first bake refined in the background.
- US3 GTAO costs more than today's SSAO (estimated +0.3 to 0.6 ms at 1080p half resolution); it
  is a new feature and needs the measurements and justification of principle VII.

## Implementation notes (P1)

What changed from the decisions above while building phase 1:

- **Cell values**: instead of a unit bent direction `b` and `v`, a cell keeps `v`, the mean open
  direction `m` (the first spherical-harmonic band of the open share) and `z2`, the zonal term of
  the second band round the vehicle's up axis. A face of normal `n` sees `v + 2 m·n + 5/4 z2
  P2(n.z)` of the sky, the projection of the visibility times the clamped cosine. Without `z2` a
  face looking up near a windscreen read up to half as bright again as the geometry gives,
  because a band of windows round the inside is mostly a second-band shape. Checked against the
  box bus worked out by hand (test `the_saloon_share_matches_the_box_worked_out_by_hand`, within
  0.04). Two words per cell (contract `gpu-vehicle-sky.md`).
- **Enclosure**: each cell also keeps the share closed when glass counts as closed; the bounce
  term applies only where it is high (inside the body), so the paint outside gets none.
- **Lookup off the surface**: the shader reads the grid one cell off the surface along its
  normal; the cells a floor cuts through also see the open air under it.
- **Two buffers**: the per-entry record table is its own binding (23) beside `vehicle_sky` (22),
  so the cells and records are rewritten only when they change.
- **Articulated sections**: the neighbour's mean inside visibility seen through the coupling face
  is taken as the section's own (`S = a / (1 - b)`), which holds for sections of one vehicle.
- **SC-001 test geometry**: the box bus's side windows run from 1.2 m to 2.25 m above the floor,
  a low-floor city bus's band, and the bus in service has seat backs, air ducts under the roof and
  riders (boxes of a person's size). A seat in the middle by the window gets about 14 % of the sky
  from geometry, and about as much of the open light on screen with the light thrown back inside.
- **Disk cache key (P3)**: each file the bake reads (the `.bus`, the model, the drawn meshes and
  the textures) enters the key by its path, size and time of last change rather than by a hash
  of its contents: an edited or replaced file changes one of them, and the key costs a few
  file-system lookups instead of reading every texture before the cache can be asked. Files are
  `<key>.vsky` in `<depot user dir>/cache/vehicle-sky/`, with a checksum over the whole file.

## R-13 What GTAO cannot see, and a sky occlusion map from above (P4 addendum, adopted)

**Finding** (P4, 2026-12-06): with GTAO reaching 4 m, the pavement in a bus shelter (roof 2.5 m
up, 4 m by 2 m, back wall and side panels) reads about a third of a stop darker than the open
pavement in the test frame; worked out by hand from the shelter's shape it sees 23 % of the
sky, over two stops darker. Today's SSAO gives nothing there. Screen space only knows what the
picture shows: the roof right above the point is seen at a grazing angle or not at all, and
side panels edge-on.

**Proposal**: beside GTAO, a sky occlusion map around the camera: the scene's depth drawn
straight down (top surfaces) and straight up (bottom surfaces) into two orthographic maps of
about 64 m by 64 m at 0.25 m, refreshed when the camera has moved a few metres. Each texel
then holds the occupied span [bottom, top]; a sky ray from a point is blocked where its height
over a texel falls inside that span. The Enhanced shader marches a few directions over a few
metres through the maps for the sky's share, and takes the lower of it and GTAO's. Vehicles
are left out of the maps (their inside has its own volume, R-1). Cost: two depth passes of the
scene within 45 m every few frames and a few dozen texture reads per pixel; to be measured
against R-12's budget.

**Outcome** (P4, 2026-12-08): GTAO is dropped. In game it left pixel-sized dark blotches on
models, and at 4 m it drew halos round objects standing metres in front of a wall; the
maintainer chose the sky map alone, times today's contact SSAO (which the `ssao` setting still
switches; the map follows the shadows setting, being the sky's shade). Marching the map for
every pixel cost 23 ms a picture on lavapipe at 640 x 360 (73.3 ms against 50.0 ms without),
while drawing the map itself cost nothing measurable. The march now runs once for a grid of
points round the camera each time the map is drawn: 128 by 128 points half a metre apart, 24
layers a metre apart from 8 m below the camera to 16 m above, 8 azimuths by 8 steps; each
point keeps its open sky facing up and, as a mean and a swing toward +x and +y, facing
sideways (one Rgba8 texel; a point inside a solid is marked and left out of the lookup). The
AO pass reads the grid's eight nearest points 0.3 m off the surface. The bench then reads
49.5 ms against 50.0 ms without the map, and the shelter test (SC-008) passes.
