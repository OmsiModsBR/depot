# Data model: unsprung mass, tyre spring and suspension types (spec 008)

Everything lives in the `physics` domain of `omsi-sim` and the `.bus` reader of `omsi-vehicle`.
Research ids (R-n) are in [research.md](research.md).

## File side (`omsi-vehicle`)

### `Axle` (existing, two new fields)

| Field | Type | From | Rule |
| --- | --- | --- | --- |
| `suspension` | `Option<SuspensionType>` | `achse_suspension` | `None` without the line; unknown word: `None` + log (R-12) |
| `steel_share` | `Option<f32>` | `achse_steel_share` | 0..1, clamped + log; ignored + log on a non-mixed axle |

`SuspensionType`: `Air`, `Mixed`, `Leaf`, `Coil`, `LeafCoil`.

### `Vehicle` (existing, one new field)

| Field | Type | From | Rule |
| --- | --- | --- | --- |
| `design_travel` | `Option<f32>` | `[depot_design_travel]` | metres, `0 ≤ t0 < 0.24`; anything else: `None` + log (R-11) |

Classic never reads these fields.

## Physics side (`omsi-sim`)

### `SuspensionLaw` (new, domain, per side, built once from the file)

| Variant | Data | Force on the body (before damper and limits) |
| --- | --- | --- |
| `Linear` | — | `k · sf · s` (today's; no entry, `Coil`) |
| `Leaf` | `f_c`, `beta` | `k · sf · s + F_f` (R-9; also `LeafCoil`) |
| `Air` | `p0`, `t0` | `sf · p0 + k · (s − t0)` (R-7) |
| `Mixed` | `p0`, `t0`, `share`, `k_steel` | `k_steel · s + (1 − share) · sf · p0 + (k − k_steel) · (s − t0)` (R-10) |

### `RigidWheel` (existing, new fields; Depot only, unused by Classic)

| Field | Meaning |
| --- | --- |
| `law: SuspensionLaw` | the side's strut law |
| `unsprung: f32` | the side's mass `m_s` (kg), half the axle's (R-6) |
| `tyre_k`, `tyre_c` | tyre stiffness and damping (R-5) |
| `tyre_deflection0` | `δ_0`, static deflection inside the file radius (R-5) |
| `travel`, `travel_rate` | `s`, `ṡ`: the strut travel and its rate (R-2) |
| `leaf_friction` | `F_f`, the leaf pack's friction force (R-9) |
| `place_offset` | the shift of the unloaded place that keeps today's rest pose (R-14) |

`compression` and `compression_rate` keep their meaning for the scripts and the drawing:
under Depot they are `travel` and `travel_rate`.

### `RigidBody` (existing, new fields)

| Field | Meaning |
| --- | --- |
| `sprung_mass` | `[mass]` less the axles (R-4); used along the body's up axis |
| `sprung_inertia` | pitch and roll less the axles' share, yaw unchanged, with its floor (R-4) |
| `sprung_cog` | the centre moved for the axles' masses (R-4) |
| `design_travel` | `t0`, from the file or 0.118 (R-11) |

`D-2` (payload) adds to the sprung body; the axles' masses never change.

### Constants (`domain/params.rs`)

| Name | Value | Basis |
| --- | --- | --- |
| `TYRE_K_SINGLE` | 1.7e6 N/m | physics (Magweba 2019) |
| `TYRE_K_TWIN` | 2.3e6 N/m | physics (Magweba 2019) |
| `TYRE_ZETA` | 0.05 | estimate (Cebon 1999) |
| `UNSPRUNG_STEERED` / `_DRIVEN` / `_FREE_TWIN` / `_FREE_SINGLE` | 800 / 1800 / 1500 / 900 kg | estimate (calculator) |
| `UNSPRUNG_REF_LOAD_*` | 7.5 / 11.5 / 10 / 7.5 t | estimate |
| `UNSPRUNG_SCALE` | 0.6..1.4 | tuned |
| `UNSPRUNG_MIN` / `_MAX` | 200 / 2500 kg | plausible range |
| `INERTIA_FLOOR_SHARE` | 0.3 | guard |
| `DESIGN_TRAVEL_REF` | 0.118 m | OMSI reference look (FR-020) |
| `LEAF_FRICTION_SHARE` | 0.10 | estimate (Fancher 1980; Hryciów 2018) |
| `LEAF_BETA` | 0.002 m | estimate |
| `MIXED_STEEL_SHARE` | 0.5 | estimate (FR-023) |

## Script variables

| Name | Direction | Value |
| --- | --- | --- |
| `Axle_Suspension_{a}_{s}` | game → script | `−s` (today's sign) |
| `Axle_Springfactor_{a}_{s}` | script → game | `sf`, meaning per law |
| `Axle_DesignTravel_{a}` | game → script, rewritten each frame | `−t0` on air and mixed axles, else 0 |

## Validation and reports (Principle IV)

Every rejection is a `log::info!` naming the file, the line and the reason, once per load, and the
documented fallback applies: unknown type → today's law; share out of range → clamped; design travel
invalid → 0.118; `k_steel > k` → limited; unsprung mass out of range → clamped; sprung inertia
below the floor → floor. Nothing panics.

## State transitions

- **Leaf friction**: sticking (`|Δs|` small, `F_f` tracks with stiffness `F_c / β`) ↔ sliding
  (`F_f` at the envelope `±F_c`). One continuous law, no switch.
- **Side in the air**: tyre force 0; the side hangs on the strut and its weight down to `−DROOP`;
  `P0` is kept.
- **Side at the stop** (`s = BUMP`): the stop pushes the body, the axle stops against it.
