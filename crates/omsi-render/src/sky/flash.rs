//! A storm's lightning flash as the renderer draws it (spec 006, FR-013/FR-014): the light it
//! throws on the scene in every mode, and in Enhanced the glow it makes in its cloud and the
//! bolt down to the ground, packed into the sky's uniform.

use crate::lighting::FlashLight;
use glam::{Vec2, Vec3};

/// How many points a bolt is drawn with (the main channel and its branches).
pub const BOLT_POINTS: usize = 24;
/// The main channel's segments, from the cloud's base to the ground.
const MAIN_SEGMENTS: usize = 12;
/// The segments of each of its two branches.
const BRANCH_SEGMENTS: usize = 4;

/// The flash's part of the Enhanced uniform: `flash` = xyz towards it, w its irradiance at the
/// camera (scene units); `point` = xyz where it is (m from the camera), w what the sky draws
/// (0 nothing, 1 a glow inside the cloud, 2 a bolt to the ground and its glow); `bolt` = the
/// bolt's points (m from the camera), w how bright the segment from the point before is
/// (1 the main channel, 0.4 a branch, 0 where a branch starts, -1 past the last point).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlashUniform {
    pub flash: [f32; 4],
    pub point: [f32; 4],
    pub bolt: [[f32; 4]; BOLT_POINTS],
    /// How many of `bolt`'s points are used (0 without a bolt).
    pub points: usize,
}

impl Default for FlashUniform {
    fn default() -> Self {
        Self {
            flash: [0.0; 4],
            point: [0.0; 4],
            bolt: [[0.0, 0.0, 0.0, -1.0]; BOLT_POINTS],
            points: 0,
        }
    }
}

impl FlashUniform {
    /// The uniform of `flash` (none: no flash), under a cloud base `base` m over the camera;
    /// the glow and the bolt only when the storm's cells are drawn (`drawn`).
    pub fn of(flash: Option<&FlashLight>, drawn: bool, base: f32) -> Self {
        let Some(f) = flash.filter(|f| f.irradiance.is_finite() && f.irradiance > 0.0) else {
            return Self::default();
        };
        let point = Vec3::from(f.point);
        let mut out = Self {
            flash: Vec3::from(f.dir).extend(f.irradiance).to_array(),
            ..Self::default()
        };
        if drawn && point.is_finite() {
            out.point = point.extend(if f.to_ground { 2.0 } else { 1.0 }).to_array();
            if f.to_ground {
                out.bolt = bolt(f.seed, point.truncate().extend(base.max(point.z)), point);
                out.points = out.bolt.iter().take_while(|p| p[3] >= 0.0).count();
            }
        }
        out
    }
}

/// The flash's light on the scene in the classic modes (Vanilla+ and DX9), which have no
/// exposure of their own: what a surface facing it gets on the scale of their sun at noon (1),
/// from its irradiance in scene units (1 = 10 000 lux), never above that sun. A bolt a
/// kilometre off (0.4) whitens the street; one ten off (0.004) is a faint flicker.
pub fn flash_classic(irradiance: f32) -> f32 {
    if !(irradiance > 0.0) {
        return 0.0;
    }
    1.0 - (-irradiance * 5.0).exp()
}

/// A number from `seed` and `k` (0..1).
fn draw(seed: u32, k: u32) -> f32 {
    let mut h = seed ^ k.wrapping_mul(0x9E37_79B9);
    h = (h ^ (h >> 16)).wrapping_mul(0x7FEB_352D);
    h = (h ^ (h >> 15)).wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0
}

/// The bolt of a flash with number `seed` from `top` (at the cloud's base) down to `ground`
/// (m from the camera): the main channel zigzags down in `MAIN_SEGMENTS` steps, a little to
/// the side at each (a fifth of the step either way, as a channel's kinks are), and two
/// branches leave it in its upper half, each fading out on its way down.
fn bolt(seed: u32, top: Vec3, ground: Vec3) -> [[f32; 4]; BOLT_POINTS] {
    let mut out = [[0.0, 0.0, 0.0, -1.0]; BOLT_POINTS];
    let fall = top.z - ground.z;
    if !(fall > 1.0) {
        return out;
    }
    let step = fall / MAIN_SEGMENTS as f32;
    let side = |k: u32| Vec2::new(draw(seed, k) - 0.5, draw(seed, k + 1) - 0.5) * 2.0;
    let mut main = [Vec3::ZERO; MAIN_SEGMENTS + 1];
    let mut drift = Vec2::ZERO;
    for (i, p) in main.iter_mut().enumerate() {
        let t = i as f32 / MAIN_SEGMENTS as f32;
        if i > 0 && i < MAIN_SEGMENTS {
            drift += side(2 * i as u32) * step * 0.4;
        }
        // (the walk pulled back so the channel ends where the flash struck)
        let xy = top.truncate().lerp(ground.truncate(), t) + drift * (1.0 - t * t);
        *p = xy.extend(top.z - fall * t);
    }
    main[MAIN_SEGMENTS] = ground;
    let mut n = 0;
    for (i, p) in main.iter().enumerate() {
        out[n] = p.extend(if i == 0 { 0.0 } else { 1.0 }).to_array();
        n += 1;
    }
    for b in 0..2u32 {
        let from = 2 + (draw(seed, 100 + b) * 4.0) as usize;
        let mut p = main[from];
        let way = side(110 + 2 * b).try_normalize().unwrap_or(Vec2::X);
        out[n] = p.extend(0.0).to_array();
        n += 1;
        for s in 0..BRANCH_SEGMENTS {
            let kink = side(200 + 10 * b + 2 * s as u32) * 0.3;
            p += ((way + kink) * step * 0.7).extend(-step * 0.6);
            let fade = 1.0 - s as f32 / BRANCH_SEGMENTS as f32;
            out[n] = p.extend(0.4 * fade).to_array();
            n += 1;
        }
    }
    out
}
