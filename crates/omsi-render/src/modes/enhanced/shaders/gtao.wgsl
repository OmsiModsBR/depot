// Enhanced's ambient occlusion: ground-truth ambient occlusion (GTAO, Jimenez et al. 2016),
// the horizon on each side of a few screen-space slices through the pixel, integrated
// against the cosine of the surface's normal. Its reach is a few metres (a shelter's roof
// over the pavement, a house's eaves, a bus standing beside the kerb) where the sampled
// hemisphere of the classic AO saw a metre at most. Shares the helpers of `ssao.wgsl`
// (view_pos, project, hash) and its blur; writes the same target (ao, distance).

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
    let band = GTAO_PI * 0.5 / f32(SKY_BANDS);
    var open = 0.0;
    var total = 0.0;
    for (var a = 0; a < SKY_AZIMUTHS; a = a + 1) {
        let phi = (f32(a) + turn) * 2.0 * GTAO_PI / f32(SKY_AZIMUTHS);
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
const GTAO_SLICES: i32 = 2;
const GTAO_STEPS: i32 = 8;
const GTAO_PI: f32 = 3.14159265;

@fragment
fn fs_gtao(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.clip.xy);
    let d0 = textureLoad(t_depth, px, 0);
    if (d0 <= 0.0) {
        return vec4<f32>(1.0, 60000.0, 0.0, 0.0); // sky
    }
    let pos = view_pos(px);
    let dx1 = view_pos(px + vec2<i32>(1, 0)) - pos;
    let dx2 = pos - view_pos(px - vec2<i32>(1, 0));
    let dy1 = view_pos(px + vec2<i32>(0, 1)) - pos;
    let dy2 = pos - view_pos(px - vec2<i32>(0, 1));
    let dxv = select(dx2, dx1, length(dx1) < length(dx2));
    let dyv = select(dy2, dy1, length(dy1) < length(dy2));
    var n = normalize(cross(dxv, dyv));
    if (dot(n, -pos) < 0.0) {
        n = -n;
    }
    let v = normalize(-pos);
    let dist = -pos.z;
    // The reach is the same metres wherever the camera is: a reach that shrank close to the
    // camera gave a corner a shorter shade the nearer it was looked at from.
    let radius = p.params.x;
    // the reach in pixels at this depth
    let right = project(pos + vec3<f32>(radius, 0.0, 0.0));
    let reach = abs(right.x - (f32(px.x) + 0.5));
    if (reach < 1.0) {
        return vec4<f32>(1.0, dist, 0.0, 0.0);
    }
    let turn = hash(in.clip.xy);
    var vis = 0.0;
    for (var s = 0; s < GTAO_SLICES; s = s + 1) {
        let phi = (f32(s) + turn) * GTAO_PI / f32(GTAO_SLICES);
        let d = vec2<f32>(cos(phi), sin(phi));
        // the slice's direction in view space (the picture's rows run down, view y up)
        let dir = vec3<f32>(d.x, -d.y, 0.0);
        let ortho = normalize(dir - v * dot(dir, v));
        let axis = cross(ortho, v);
        let pn = n - axis * dot(n, axis);
        let pn_len = length(pn);
        if (pn_len < 1e-4) {
            vis = vis + 1.0;
            continue;
        }
        let cos_n = clamp(dot(pn / pn_len, v), -1.0, 1.0);
        let n_angle = sign(dot(pn, ortho)) * acos(cos_n);
        // the highest horizon on each side, faded to the side's floor past the reach
        var h = vec2<f32>(-1.0, -1.0);
        for (var k = 1; k <= GTAO_STEPS; k = k + 1) {
            // (denser close to the point, where the shade of a corner lies: the share of the
            // reach grows with the square of the step, and at least a pixel a step)
            let share = (f32(k) - 1.0 + turn) / f32(GTAO_STEPS);
            let t = max(share * share * reach, f32(k));
            for (var side = 0; side < 2; side = side + 1) {
                let sgn = select(-1.0, 1.0, side == 1);
                let q = vec2<i32>(in.clip.xy + d * t * sgn);
                if (q.x < 0 || q.y < 0 || q.x >= i32(p.params.z) || q.y >= i32(p.params.w)) {
                    continue;
                }
                if (textureLoad(t_depth, q, 0) <= 0.0) {
                    continue;
                }
                let w = view_pos(q) - pos;
                let l = length(w);
                let c = dot(w / max(l, 1e-4), v);
                // (full weight to three quarters of the reach, none past it: the distance
                // in space, so what stands metres in front of the point, seen beside it
                // on the screen, is out of reach)
                let fade = clamp(4.0 - 4.0 * l / radius, 0.0, 1.0);
                let ch = mix(-1.0, c, fade);
                if (side == 1) {
                    h.y = max(h.y, ch);
                } else {
                    h.x = max(h.x, ch);
                }
            }
        }
        let h0 = n_angle + max(-acos(h.x) - n_angle, -GTAO_PI * 0.5);
        let h1 = n_angle + min(acos(h.y) - n_angle, GTAO_PI * 0.5);
        let sn = sin(n_angle);
        let a0 = -cos(2.0 * h0 - n_angle) + cos_n + 2.0 * h0 * sn;
        let a1 = -cos(2.0 * h1 - n_angle) + cos_n + 2.0 * h1 * sn;
        vis = vis + pn_len * 0.25 * (a0 + a1);
    }
    // what the screen cannot see, a roof over the point, from the sky occlusion map. The two
    // see different things (the slices the walls and what stands beside the point, the map
    // what is over it), so their shares multiply.
    let wp = (p.inv_view * vec4<f32>(pos, 1.0)).xyz;
    let wn = normalize((p.inv_view * vec4<f32>(n, 0.0)).xyz);
    var ao = vis / f32(GTAO_SLICES) * sky_map_open(wp, wn, turn);
    // far away the reach covers whole buildings in a few pixels: fade it out with distance
    ao = mix(ao, 1.0, clamp((dist - 60.0) / 140.0, 0.0, 1.0));
    // (clamp of a NaN is not safe on every GPU)
    let ao_ok = select(1.0, clamp(ao, 0.0, 1.0), (bitcast<u32>(ao) & 0x7f800000u) != 0x7f800000u);
    return vec4<f32>(ao_ok, dist, 0.0, 0.0);
}
