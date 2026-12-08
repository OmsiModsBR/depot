// Enhanced's ambient occlusion: the contact occlusion of `ssao.wgsl` (when the setting has it
// on) times the share of the sky the sky occlusion map leaves open over the point, a soft
// shade under roofs, trees and eaves that a screen-space search cannot see (spec 009, US3).
// The map is drawn in the world from above, so its shade does not change with the camera.
// Writes the same target (ao, distance) and shares the blur.

// The sky occlusion map (`passes/sky_map.rs`): tops in the left half, undersides facing down
// in the right half, depth 0 at the top of its box.
@group(0) @binding(3) var t_sky_map: texture_depth_2d;

// The map's march: azimuths round the point (turned by the pixel's pattern, which the blur
// averages over sixteen turns), steps out along each (the first one a quarter of a metre,
// each the last times SKY_GROWTH: about eight metres at the last), and the sky above the
// horizon cut into elevation bands, each blocked or open.
const SKY_AZIMUTHS: i32 = 4;
const SKY_STEPS: i32 = 8;
const SKY_FIRST: f32 = 0.25;
const SKY_GROWTH: f32 = 1.65;
const SKY_BANDS: u32 = 8u;

// The share of the sky (cosine-weighted about the normal `wn`, world) the map leaves open
// over the point `wp` (render-origin relative world); 1 without a map. A column of the map
// blocks the elevations at which a ray from the point passes inside it, between its
// underside and its top (from its top down when nothing there faces down); two blocked
// columns one after the other along a ray block what lies between them too, so that a roof
// is not seen as a row of slits.
fn sky_map_open(wp: vec3<f32>, wn: vec3<f32>, turn: f32) -> f32 {
    if (p.sky.x < 0.5) {
        return 1.0;
    }
    // near the map's edge the rays leave it early: faded out to the open sky there, and
    // past it (most of a street's picture) not marched at all
    let at = p.sky_map * vec4<f32>(wp, 1.0);
    let edge = clamp((max(abs(at.x), abs(at.y)) - 0.7) / 0.25, 0.0, 1.0);
    if (edge >= 1.0) {
        return 1.0;
    }
    let texels = p.sky.w;
    // (off the surface: the point's own column, a wall's roof beside it, is not over it)
    let start = wp + wn * 0.3;
    let band = SKY_PI * 0.5 / f32(SKY_BANDS);
    var open = 0.0;
    var total = 0.0;
    for (var a = 0; a < SKY_AZIMUTHS; a = a + 1) {
        let phi = (f32(a) + turn) * 2.0 * SKY_PI / f32(SKY_AZIMUTHS);
        let dir = vec2<f32>(cos(phi), sin(phi));
        var blocked = 0u;
        var prev = vec2<f32>(0.0);
        var had = false;
        var t = SKY_FIRST;
        for (var k = 0; k < SKY_STEPS; k = k + 1) {
            let c = p.sky_map * vec4<f32>(start.xy + dir * t, start.z, 1.0);
            if (abs(c.x) >= 1.0 || abs(c.y) >= 1.0) {
                break;
            }
            let px = vec2<i32>(i32((c.x * 0.5 + 0.5) * texels), i32((0.5 - c.y * 0.5) * texels));
            let top_d = textureLoad(t_sky_map, px, 0);
            var span = vec2<f32>(-1.0);
            if (top_d < 1.0) {
                let under_d = textureLoad(t_sky_map, px + vec2<i32>(i32(texels), 0), 0);
                let top = p.sky.y + p.sky.z * (1.0 - 2.0 * top_d);
                // (a single surface is both: the two may differ by a rounding either way)
                var under = min(p.sky.y - p.sky.z * (1.0 - 2.0 * under_d), top);
                if (under_d >= 1.0) {
                    under = -1.0e4;
                }
                span = vec2<f32>(atan2(under - start.z, t), atan2(top - start.z, t));
            }
            if (span.y > 0.0) {
                if (had) {
                    span = vec2<f32>(min(span.x, prev.x), max(span.y, prev.y));
                }
                let b0 = u32(clamp(span.x / band, 0.0, f32(SKY_BANDS) - 1.0));
                let b1 = u32(clamp(span.y / band, 0.0, f32(SKY_BANDS) - 1.0));
                blocked = blocked | (((2u << b1) - 1u) & ~((1u << b0) - 1u));
                prev = span;
                had = true;
            } else {
                had = false;
            }
            t = t * SKY_GROWTH;
        }
        for (var b = 0u; b < SKY_BANDS; b = b + 1u) {
            let e = (f32(b) + 0.5) * band;
            let d = vec3<f32>(dir * cos(e), sin(e));
            let w = max(dot(wn, d), 0.0) * (sin(f32(b + 1u) * band) - sin(f32(b) * band));
            total = total + w;
            if (((blocked >> b) & 1u) == 0u) {
                open = open + w;
            }
        }
    }
    if (total < 1.0e-4) {
        return 1.0;
    }
    return mix(open / total, 1.0, edge);
}

// two slices turned by the pixel's 4x4 pattern (32 directions over the blur's window), eight
// steps along each side
const SKY_PI: f32 = 3.14159265;

@fragment
fn fs_sky_map_ao(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.clip.xy);
    if (textureLoad(t_depth, px, 0) <= 0.0) {
        return vec4<f32>(1.0, 60000.0, 0.0, 0.0); // sky
    }
    let pos = view_pos(px);
    let n = depth_normal(px, pos);
    var ao = 1.0;
    if (p.shift.z > 0.5) {
        ao = contact_ao(pos, n, in.clip.xy);
    }
    let wp = (p.inv_view * vec4<f32>(pos, 1.0)).xyz;
    let wn = normalize((p.inv_view * vec4<f32>(n, 0.0)).xyz);
    ao = ao * sky_map_open(wp, wn, hash(in.clip.xy));
    return vec4<f32>(safe_ao(ao), -pos.z, 0.0, 0.0);
}
