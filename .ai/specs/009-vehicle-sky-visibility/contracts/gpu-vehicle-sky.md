# Contract: vehicle sky storage buffer and shader lookup

Binding: scene group 0, one new read-only storage buffer `vehicle_sky: array<u32>`, Enhanced
scene pipelines only (Vanilla+ pipelines do not declare it).

Layout (32-bit words):

```text
[0]                 record count R
[1]                 entry table offset T (word index), [2] entry count N
[3 .. 3 + 16 R]     records, 16 words each:
                      0..11  world_to_grid (3 rows of vec4, f32 bits)
                      12     dims packed: x 11 bits, y 10 bits, z 11 bits
                      13     cell offset (word index into this buffer)
                      14     bounce_e rgb as packed half floats (r,g in one word)
                      15     bounce_e b (half) + flags
[T .. T + N]        entry table: per draw entry (the index `inst_params` uses), its record
                    index or 0xFFFFFFFF
[...]               cells, one word each, x fastest, then y, then z
```

Cell word: bits 0-7 `v` (0..255 = 0..1), bits 8-15 and 16-23 bent direction (octahedral),
bits 24-31 flags (bit 0 inside-solid).

Per-instance record index: read from the entry table above. `inst_params` is unchanged (it is
shared with Vanilla+, FR-012).

Mirrors drawn by Enhanced (`mirror_enhanced`) bind the same buffer.

Shader contract (`enhanced.wgsl`):

- `vehicle_sky_at(world, n) -> vec4<f32>`: rgb sky and ground irradiance after occlusion (bent
  direction, visibility), a = visibility; outside the grid or without a record it returns the
  unoccluded `sh_irradiance(n)` and 1.
- `vehicle_bounce(record) -> vec3<f32>`: the record's `bounce_e`, weighted by `1 - v` at the point.
- The ambient term uses these in place of the removed cab rule; ambient occlusion keeps its full
  strength everywhere.
