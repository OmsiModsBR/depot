//! `D-8`: the force a tyre passes on from its slip (the model of Dugoff, Fancher and Segel,
//! with combined slip), its stiffness, its slip angle lagged over its relaxation length and the
//! band of speeds over which these forces take over from `C-7` and `D-3`, as the model document
//! `docs/physics/depot-model.md` has them. Pure functions: the Engine rules call them.

use crate::physics::domain::params::{
    CORNERING_FALL, CORNERING_LINEAR, HANDOVER_HIGH, HANDOVER_LOW, LONGITUDINAL_PER_LOAD,
    PEAK_SCALE, SLIDING_GRIP, SLIDING_SHARE, SLIDING_SPEED, SLIP_SPEED_MIN, SLOPE_STEP,
    STEER_COMPLIANCE, TWIN_WIDTH, TYRE_RELAXATION, WHEEL_RADIUS_MIN,
};

/// What a tyre passes on: its force along it (`x`, N, forward) and across it (`y`, N, to its
/// right), and whether it slides: it passes `SLIDING_GRIP` of the road's grip or more, where its
/// force hardly grows with its slip any more.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TyreForce {
    pub x: f32,
    pub y: f32,
    pub sliding: bool,
}

/// How much of the tyre forces of `D-8` act on a body going `forward_speed` m/s (0: only
/// `C-7` and `D-3`; 1: only `D-8`).
pub fn handover_weight(forward_speed: f32) -> f32 {
    if !forward_speed.is_finite() {
        return 0.0;
    }
    ((forward_speed.abs() - HANDOVER_LOW) / (HANDOVER_HIGH - HANDOVER_LOW)).clamp(0.0, 1.0)
}

/// The tyre's slip angle as its motion gives it (rad): `v_y` across it (m/s, to its right)
/// over `v_x` along it, at least [`SLIP_SPEED_MIN`], whichever way it rolls.
pub fn kinematic_slip_angle(v_x: f32, v_y: f32) -> f32 {
    let along = v_x.abs().max(SLIP_SPEED_MIN);
    let a = (v_y / along).atan();
    if a.is_finite() {
        a
    } else {
        0.0
    }
}

/// The lagged slip angle after a substep of `h` s: it follows the kinematic one `alpha_kin`
/// over the distance the tyre rolls, `TYRE_RELAXATION`, with the exact exponential step (stable
/// at any speed and step). A step of `h <= 0` changes nothing; a value that is not finite
/// starts again from the kinematic one.
pub fn relax(alpha_lag: f32, alpha_kin: f32, v_x: f32, h: f32) -> f32 {
    // (NaN as well as a step that is not forward)
    if h.is_nan() || h <= 0.0 {
        return alpha_lag;
    }
    let share = 1.0 - (-v_x.abs() * h / TYRE_RELAXATION).exp();
    let next = alpha_lag + (alpha_kin - alpha_lag) * share;
    if next.is_finite() {
        next
    } else if alpha_kin.is_finite() {
        alpha_kin
    } else {
        0.0
    }
}

/// The cornering stiffness (N/rad) of one tyre with load `load` (N): it grows less than the
/// load and stays at its largest above `CORNERING_LINEAR / (2 CORNERING_FALL)`.
pub fn tyre_cornering_stiffness(load: f32) -> f32 {
    let f = load.clamp(0.0, CORNERING_LINEAR / (2.0 * CORNERING_FALL));
    (CORNERING_LINEAR - CORNERING_FALL * f) * f
}

/// The cornering stiffness (N/rad) of an axle side carrying `load` (N) on `tyres` tyres (2 for
/// twin tyres, which share it), lowered by the steering's compliance when the axle follows the
/// steering wheel.
pub fn cornering_stiffness(load: f32, tyres: f32, steered: bool) -> f32 {
    let n = tyres.max(1.0);
    let c = n * tyre_cornering_stiffness(load / n);
    if steered {
        c * STEER_COMPLIANCE
    } else {
        c
    }
}

/// How many tyres an axle side has, from its widths (m): two when the band between
/// `achse_minwidth` and `achse_maxwidth` is wider than `TWIN_WIDTH` on each side; one without
/// a valid inner width.
pub fn tyres_per_side(max_width: f32, min_width: f32) -> f32 {
    let valid = min_width > 0.0 && min_width < max_width;
    if valid && (max_width - min_width) / 2.0 > TWIN_WIDTH {
        2.0
    } else {
        1.0
    }
}

/// The road's grip as the tyre has it at sliding speed `slide` (m/s): `PEAK_SCALE · mu` while
/// it hardly slides, falling towards `SLIDING_SHARE` of that as it slides faster.
pub fn friction(mu: f32, slide: f32) -> f32 {
    let fall = (-slide.abs() / SLIDING_SPEED).exp();
    PEAK_SCALE * mu * (SLIDING_SHARE + (1.0 - SLIDING_SHARE) * fall)
}

/// The Dugoff force of a tyre with load `load` (N), longitudinal slip `kappa` (clamped to
/// [−1, 1]), the tangent of its slip angle `tan_alpha`, the road's grip `mu_d` (from
/// [`friction`]) and its stiffnesses across (`c_alpha`, N/rad) and along (`c_s`, N per unit
/// slip). A tyre without load, or with anything that is not finite, passes nothing.
pub fn dugoff(
    load: f32,
    kappa: f32,
    tan_alpha: f32,
    mu_d: f32,
    c_alpha: f32,
    c_s: f32,
) -> TyreForce {
    if !load.is_finite() || load <= 0.0 || !tan_alpha.is_finite() || !mu_d.is_finite() {
        return TyreForce::default();
    }
    let kappa = if kappa.is_finite() {
        kappa.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let free = 1.0 - kappa.abs();
    let demand = ((c_s * kappa).powi(2) + (c_alpha * tan_alpha).powi(2)).sqrt();
    if !demand.is_finite() || demand <= 0.0 {
        return TyreForce::default();
    }
    let lambda = mu_d * load * free / (2.0 * demand);
    // (past the peak, `f / (1 − |κ|)` written without the division, so that a locked wheel,
    // `κ = ±1`, passes the road's grip in the direction of its slip)
    // (past `λ = 1` the force is `(1 − λ / 2)` of the road's grip)
    let force = if lambda < 1.0 {
        let scale = mu_d * load * (2.0 - lambda) / (2.0 * demand);
        TyreForce {
            x: c_s * kappa * scale,
            y: -c_alpha * tan_alpha * scale,
            sliding: 1.0 - lambda / 2.0 >= SLIDING_GRIP,
        }
    } else {
        TyreForce {
            x: c_s * kappa / free,
            y: -c_alpha * tan_alpha / free,
            sliding: false,
        }
    };
    if force.x.is_finite() && force.y.is_finite() {
        force
    } else {
        TyreForce::default()
    }
}

/// A tyre of `D-8` on the ground this substep, as the Engine rule reads it.
#[derive(Debug, Clone, Copy)]
pub struct TyreInput {
    /// The load of the axle side (N), the road's grip under it (`C-5`) and how many tyres it has.
    pub load: f32,
    pub mu: f32,
    pub tyres: f32,
    /// Whether its axle follows the steering wheel.
    pub steered: bool,
    /// Its speed along it at the contact point (m/s).
    pub v_x: f32,
    /// Its longitudinal slip (0 while the wheel rolls with the road).
    pub kappa: f32,
}

/// The force of tyre `t` with its lagged slip angle `alpha` (rad), the road's grip falling with
/// how fast it slides.
pub fn tyre_force(t: &TyreInput, alpha: f32) -> TyreForce {
    let tan_alpha = alpha.tan();
    let slide = t.v_x.abs() * (t.kappa * t.kappa + tan_alpha * tan_alpha).sqrt();
    dugoff(
        t.load,
        t.kappa,
        tan_alpha,
        friction(t.mu, slide),
        cornering_stiffness(t.load, t.tyres, t.steered),
        LONGITUDINAL_PER_LOAD * t.load.max(0.0),
    )
}

/// The wheel's longitudinal slip (`κ`, in [−1, 1]): how much faster its tread turns (`omega`
/// rad/s at radius `r` m) than the road passes under it (`v_x` m/s), over that speed, at least
/// [`SLIP_SPEED_MIN`]. Positive while it spins under drive, −1 locked; 0 for anything not finite.
pub fn longitudinal_slip(omega: f32, r: f32, v_x: f32) -> f32 {
    let kappa = (omega * r - v_x) / v_x.abs().max(SLIP_SPEED_MIN);
    if kappa.is_finite() {
        kappa.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// What turns a wheel over a substep: its spin (rad/s), radius (m) and `achse_inertia_inv`, the
/// drive and what the brake (and the rolling resistance) can hold, both as forces at the
/// ground (N), and the substep (s).
#[derive(Debug, Clone, Copy)]
pub struct SpinInput {
    pub omega: f32,
    pub radius: f32,
    pub inertia_inv: f32,
    pub drive: f32,
    pub brake: f32,
    pub h: f32,
}

/// How a wheel turns after a substep (see [`spin_step`]): at a spin (rad/s), or held still by
/// its brake.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spin {
    Turning(f32),
    Locked,
}

impl Spin {
    /// The spin (rad/s): 0 while locked.
    pub fn omega(self) -> f32 {
        match self {
            Spin::Turning(omega) => omega,
            Spin::Locked => 0.0,
        }
    }
}

/// The wheel's spin after a substep, its tyre passing `force(ω)` along the road (N, forward):
/// the drive turns it, the brake holds it like Coulomb friction (never turning it back: a wheel
/// it stops stays locked while the drive and the tyre's pull do not beat it), and the tyre's
/// force turns it back, as the axle's existing slipping wheel turns (`inertia_inv` per newton at
/// the ground). Semi-implicit in the tyre's force (its slope in `ω` at the start of the
/// substep), so that a light wheel stays stable at any substep.
pub fn spin_step(s: SpinInput, force: impl Fn(f32) -> f32) -> Spin {
    let r = s.radius.max(WHEEL_RADIUS_MIN);
    let a = s.h.max(0.0) * s.inertia_inv.max(0.0);
    // (the force and its slope in `ω` at `from`, the slope one-sided over `SLOPE_STEP` of
    // tread speed)
    let step = |from: f32, f0: f32, brake: f32| {
        let d = SLOPE_STEP / r;
        let slope = ((force(from + d) - f0) / d).max(0.0);
        from + a * (s.drive - brake - f0) / (1.0 + a * slope)
    };
    let turning = (s.omega != 0.0)
        .then(|| step(s.omega, force(s.omega), s.brake * s.omega.signum()))
        .filter(|next| next.signum() == s.omega.signum() || s.brake <= 0.0);
    // standing (or stopped by the brake within the substep): it turns only when the drive and
    // the tyre's pull beat the brake, and then the brake holds against that
    let next = turning.or_else(|| {
        let f0 = force(0.0);
        let net = s.drive - f0;
        if net.abs() <= s.brake {
            return None;
        }
        Some(step(0.0, f0, s.brake * net.signum())).filter(|next| next.signum() == net.signum())
    });
    match next {
        Some(omega) if omega.is_finite() => Spin::Turning(omega),
        _ => Spin::Locked,
    }
}
