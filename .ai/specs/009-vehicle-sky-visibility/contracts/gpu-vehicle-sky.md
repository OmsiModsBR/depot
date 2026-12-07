# Contract: vehicle sky storage buffers and shader lookup

Bindings: scene group 0, two read-only storage buffers, declared by the Enhanced scene shader
only (Vanilla+ pipelines do not read them; where storage buffers are not available the GLSL path
swaps them for stubs that return "no record"):

- binding 22 `vehicle_sky: array<u32>`: header, cells and records;
- binding 23 `sky_entries: array<u32>`: one word per draw entry (the index `inst_params` uses),
  the entry's record or `0xFFFFFFFF` (no record). Written with the instance data, so
  `inst_params` and the Vanilla+ layout are unchanged (FR-012).

`vehicle_sky` layout (32-bit words):

```text
[0]                   records offset (word index), [1] record count R, [2] cell words,
                      [3] strength (f32 bits: the share is shown as share^strength)
[4 .. 4 + cell words] the types' cells, 4 words each, x fastest, then y, then z
[records offset ..]   records, 20 words each:
                        0..11  world_to_grid (3 rows of vec4, f32 bits; a row's length is
                               1 / cell)
                        12     dims packed: x bits 0-10, y bits 11-21, z bits 22-31
                        13     cell offset (word index into this buffer)
                        14     sun bounce coefficient (f32 bits, this frame's sun direction)
                        15     sky bounce coefficient (f32 bits)
                        16..18 a world point just above the roof (shadow and cloud probe for
                               the sun that enters)
                        19     open fraction of each kept moving part, 8 bits each (FR-016)
```

Cell words (`pack_cell`):

- word 0: `v` bits 0-11 (0..1), `enclosure` bits 12-19 (0..1), `z2` bits 20-31 (-0.5..1);
- word 1: `m.x`, `m.y`, `m.z` in 10 bits each (signed, ±0.5 as ±511);
- word 2: `opened[k]`, 8 bits each (0..1): what `v` gains with kept moving part `k` out of the
  way; the shader adds `Σ opened[k] · open[k]` (record word 19) to `v`.
- word 3: `v_clear` bits 0-11 (0..1): `v` with every pane clear. The shader shows the face's
  share as `pow(share / g, strength) · g`, `g = v / v_clear` (what the glass lets through,
  kept whole; the strength applies to the darkening by opaque geometry only).

`v` is the share of directions open to the sky (glass by its transmission), `m` the mean open
direction `(1/4π) ∫ open ω dω`, `z2` the mean of the open share times `P2(ω.z)` (the zonal
second-band term round the vehicle's up axis), `enclosure` the share closed when glass counts as
closed.

Shader contract (`enhanced.wgsl`):

- `vehicle_sky_at(world, n, entry) -> VehicleSky { e, open, inside, bounce }`: the cell one cell
  off the surface along `n` (trilinear, 8 cells), the face's open share
  `Vn = clamp(v + 2 m·n + 5/4 z2 P2(n.z))`, `e = sh_irradiance(normalize(n + 2m)) * Vn`,
  `inside = smoothstep(0.7, 0.95, enclosure)`,
  `bounce = (sun * coefSun + avg_e * coefSky) * inside * (1 - Vn)`. Outside the grid or without a
  record: `e = sh_irradiance(n)`, `open = 1`, `inside = 0`, no bounce.
- The ambient term uses `e` and `bounce` in place of the removed cab rule; ambient occlusion keeps
  its full strength everywhere. The probe's sky reflection (not an envmap's photo) is scaled by
  `mix(1, open, inside)`. Misted glass is lit from the cab side by the same lookup.
- Mirrors drawn by Enhanced (`mirror_enhanced`) bind the same buffers.
