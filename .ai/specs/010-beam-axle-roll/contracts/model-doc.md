# Contract: `D-11` in `docs/physics/depot-model.md`

A new entry after `D-10`, in the format of the others:

- **Inputs**: per axle `achse_suspension` (required), `achse_spring_track`, `achse_roll_centre`,
  `achse_antiroll`, `achse_rebound_share`, `achse_maxwidth`, `achse_minwidth`, wheel radius;
  `D-10`'s side states; the tyres' side forces (`D-8`).
- **Outputs**: the strut force at each spring, handed to the body at `±t_s/2` and to the two sides by
  the beam's lever; the bar's moment; the side forces' moment at the roll centre on the axle.
- **Module**: `physics/implementation/depot/beam_axle.rs`, reached through `engine.rs`.
- **Basis**: *physics* (beam statics, roll centre of a solid axle, Gillespie 1992), *estimated* (the
  defaults by type, from the SRT Calculator generic steel values, Dixon 2007, Kong et al. 2014).
- **Status**: planned, then implemented per phase.

Equations (with `t_t` tyre track, `t_s` spring track, `r` rebound share, `c` = `achse_daempfer`):

```text
z      = (s_L + s_R) / 2          φ_a = (s_L − s_R) / t_t
s_sp,L = z + (t_s/2)·φ_a          s_sp,R = z − (t_s/2)·φ_a
c_sp   = 2c·r   while s_sp shrinks (rebound)      2c·(1 − r)   while it grows (bump)
F_sp   = law(s_sp) + c_sp·ṡ_sp    spring part within [0, F_max], damping part may pull
side L ← F_sp,L·(1/2 + t_s/(2 t_t)) + F_sp,R·(1/2 − t_s/(2 t_t))   (and mirrored for R)
M_bar  = K_bar · (φ_body − φ_a)   on body and axle, opposite
ΔN_t   = ± Σ F_y · h_rc / t_t     on the two tyres; F_y reaches the body at h_rc
```

Also in the same PR:

- `D-10`: "Without a type entry ... the linear law" replaced by "the type is required (`D-11`); an
  axle without it runs as `air` and is reported".
- Spec 008 FR-018 marked superseded by spec 010 FR-007 in the spec's own file.
