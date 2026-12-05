# Data model: Cumulonimbus storm clouds, lightning and thunder

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

## CloudKind (weather, `omsi-content`)

Parsed once from the weather file's `[clouds]` type and from the METAR (research R-9):
`Clear`, `Cumulus(1..=3)`, `Overcast`, `Cumulonimbus`, `Other(String)` (an unknown type keeps
today's 0.5 cover). METAR: a cloud group ending in `CB` or `TCU`, or `TS` in the present weather,
gives `Cumulonimbus` with the group's base and its cover rank (FEW 1, SCT 2, BKN 3, OVC 4).

## StormCell (CPU, `Copy`)

| Field | Unit | Rule |
| --- | --- | --- |
| `centre` | m, clouds' frame (before the drift) | jittered grid, 120 km square |
| `base_radius` | m | 3000-6000 |
| `top` | m above the map's height zero (absolute, not above the base) | 8000-12000, 11000 by default (the tropopause), never below base + 3000; the cell's height is `top - base` |
| `anvil_radius` | m | 1.5-3 x `base_radius` |
| `born` | s of game time | the strength ramp starts here |
| `life` | s | 1800-3600 |
| `strength(t)` | 0..1 | smoothstep up over the first 20 %, 1, smoothstep down over the last 25 % |

## Storm (CPU, per frame)

| Field | Rule |
| --- | --- |
| `cells` | `[StormCell; 8]` + `count` (research R-9) |
| `base` | the weather's cloud height (no floor, spec 005 Q2) |
| `precip` | the weather's precipitation kind and peak strength (rain or snow) |
| `seed` | from the weather's identity and the game day |
| `drawn` | the storm setting (FR-021): whether Enhanced draws the cells |

Derived each frame: `precip_at(position)` (FR-017: peak strength x a radial profile, full in the
core, smoothstep to 0 over the outer quarter of the shaft radius 0.6 x `base_radius`), the cells
within 60 km for the renderer. (The sky-light cover share, R-4, is derived by the renderer, which
knows the camera's height and grows the cells: `sky::StormCells::sky_cover`.)

## Flash (CPU, `Copy`)

| Field | Rule |
| --- | --- |
| `cell` | index of the cell |
| `kind` | `InCloud` or `ToGround` |
| `point` | m, world (in the cell; at the ground below the base for `ToGround`) |
| `start` | s of game time |
| `envelope` | 0.1-0.5 s, 1-3 flickers |
| `strength` | 0..1 x the cell's strength |

Scheduler: per active cell, a Poisson process of 2-6 flashes a minute when mature (0 while
`strength` < 0.5), seeded per cell; pure function of (seed, time).

## Thunder (CPU, audio)

| Field | Rule |
| --- | --- |
| `due` | `flash.start + distance / 343` (SC-008) |
| `distance` | m, camera to `flash.point` |
| `sample` | crack below 1 km, rumble beyond |
| `gain`, `low_pass` | fall and grow with distance |

Queue: a fixed ring of 16; a thunder due while paused or with sound off is dropped.

## Renderer input (`omsi-render`, see contracts/storm.md)

`Lighting::storm: Option<StormLight>`, with up to 8 cells (2 x `vec4` each: centre xy, base radius,
top; anvil radius, lean xy, strength), `base`, `drawn`, the sky-light cover share, and
`flash: Option<FlashLight>` (direction from the camera, irradiance, point and kind for the sky's glow
and the bolt).
