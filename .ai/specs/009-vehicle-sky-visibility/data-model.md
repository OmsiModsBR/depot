# Data Model: Sky light inside vehicles in Enhanced

## BlockingSet (bake input, per vehicle type)

| Field | Type | Notes |
| --- | --- | --- |
| `triangles` | positions in the vehicle frame, at rest | merged from the type's meshes; animated meshes at their rest pose |
| `slot_kind` | per triangle: `Solid`, `CutOut(coverage)`, `Glass(texture, material alpha)` | from `shadow_caster` (research R-3); glass transmission read per hit from the texture alpha (FR-015); slots that cast nothing are left out |
| `uvs` | per vertex | for the per-hit alpha lookup |
| `albedo` | per triangle, linear rgb | texture mean × material diffuse colour (R-6) |
| `coupling` | optional front/back planes with the body cross-section | from `[coupling_front]` / `[coupling_back]` (R-5) |

Validation: triangles with a NaN or zero area are dropped; an empty set gives no volume (FR-009).

## SkyVolume (bake output, per vehicle type and resolved texture set)

| Field | Type | Notes |
| --- | --- | --- |
| `origin` | vec3 (vehicle frame) | grid corner, blocking bounds minus 0.5 m |
| `cell` | f32 | 0.20 m, larger for big types (R-2) |
| `dims` | 3 × u16 | at most 65 536 cells in all |
| `cells` | 2 × `u32` per cell | `v`, `enclosure`, `z2` and the mean open direction `m` (contract `gpu-vehicle-sky.md`); cells inside solids are filled from their neighbours at bake time |
| `bounce` | `BounceModel` | below |
| `key` | hash | every file the bake reads + bake version (disk cache, FR-014) |

## BounceModel (per vehicle type)

| Field | Type | Notes |
| --- | --- | --- |
| `rho` | f32 | mean inside reflectance, 0..0.9 |
| `a_in` | f32 (m²) | inside surface area |
| `sky_in` | f32 | mean `v` of the inside surfaces |
| `sun_in` | 64 × f32 | sunlight entering per unit irradiance, per sun direction in the vehicle frame |

## VolumeRecord (per vehicle instance, per frame)

| Field | Type | Notes |
| --- | --- | --- |
| `world_to_grid` | 3 × 4 affine | from the body pose (render-origin relative) |
| `dims`, `cell_offset` | u32 | where the type's cells start in the shared buffer |
| `bounce` | 2 × f32 | sun and sky coefficients of R-6 for this frame's sun direction; the shader multiplies them by the sun and sky light |
| `probe` | vec3 | a world point above the roof where the shader reads the sun's shadow and cloud shade |

Lifecycle: a volume (type and texture set) is `Pending` (bake queued), `Ready` (cells in the buffer) or `Failed` (logged,
never retried in the session). Instances of a `Pending`/`Failed` type carry no record. A type
leaves the buffer when its last instance is released; the buffer is compacted when it grows past
twice its live size.

## Instance link

`Instance::sky_record: Option<u32>`: set for every part of a vehicle and for the people riding in
it; `None` for scenery and for people on foot.
