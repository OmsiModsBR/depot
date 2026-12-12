# Data model: Beam axle roll

## `Axle` (`omsi-vehicle`, file)

| Field | Type | From | Default |
| --- | --- | --- | --- |
| `suspension` | `Option<SuspensionType>` | `achse_suspension` | `None` → read as `Air` by the physics, logged |
| `spring_track` | `Option<f32>` | `achse_spring_track` | type default |
| `roll_centre` | `Option<f32>` | `achse_roll_centre` | type default |
| `antiroll` | `Option<f32>` | `achse_antiroll` (kN·m/rad) | type default |
| `rebound_share` | `Option<f32>` | `achse_rebound_share` | 0.75 |

The file keeps `None` for what it does not say; defaults and ranges are the physics' (one place).

## `BeamAxle` (`omsi-sim` physics domain, NEW, one per axle of a rigid body)

| Field | Meaning |
| --- | --- |
| `sides` | indices of its two `RigidWheel`s (left, right) |
| `tyre_track` | `t_t`, from the two sides' attach points |
| `spring_track` | `t_s`, resolved and clamped |
| `roll_centre` | `h_rc` over the road, resolved and clamped |
| `antiroll` | `K_bar`, N·m/rad |
| `rebound_share` | `r` |

Built once with the body (`fit_axles`); the per-side state stays on `RigidWheel` (`D-10`).

## `SuspensionLaw`

`Linear` remains only for `coil`; `None` maps to `Air` (R-8).

## Type defaults (`physics/domain/params.rs`)

One table per type and axle role (steered / other), values of research R-4 to R-7, each a named
*estimated* constant.

## Validation

| Value | Range | Outside |
| --- | --- | --- |
| spring track | 0.3 m to `t_t` | clamped, logged |
| roll centre | 0 to `[cog]` z − 0.1 m | clamped, logged |
| antiroll | 0 to 10 000 kN·m/rad | clamped, logged |
| rebound share | 0.5 to 0.95 | clamped, logged |
| missing type | — | `Air`, logged |

One log line per vehicle (all axles' clamps together).
