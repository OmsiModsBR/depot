// Enhanced's ambient occlusion: the contact occlusion of `ssao.wgsl` (when the setting has it
// on) times the share of the sky the sky occlusion map leaves open over the point, a soft
// shade under roofs, trees and eaves that a screen-space search cannot see (spec 009, US3).
// The map is drawn in the world from above, so its shade does not change with the camera.
// Writes the same target (ao, distance) and shares the blur.

// The sky grid (`sky_grid.wgsl`): each layer's points round the camera, rgba the open sky
// for a surface facing up (r, 0 inside a solid) and for one facing sideways (g mean, b and a
// its swing toward +x and +y about one half).
@group(0) @binding(3) var t_sky_grid: texture_2d_array<f32>;

// The share of the sky (cosine-weighted about the normal `wn`, world) the sky occlusion map
// leaves open over the point `wp` (render-origin relative world); 1 without a map. Read from
// the sky grid a little off the surface, between its eight nearest points (those inside a
// solid left out); a surface's share between facing up and facing sideways is weighed by the
// squares of its normal's parts.
fn sky_map_open(wp: vec3<f32>, wn: vec3<f32>) -> f32 {
    if (p.sky.x < 0.5) {
        return 1.0;
    }
    let q = wp + wn * 0.3;
    // near the map's edge the grid's points saw the open sky past it: faded out to the
    // open sky there, and past it (most of a street's picture) not read at all
    let at = p.sky_map * vec4<f32>(q, 1.0);
    let edge = clamp((max(abs(at.x), abs(at.y)) - 0.7) / 0.25, 0.0, 1.0);
    if (edge >= 1.0) {
        return 1.0;
    }
    let n = f32(SKY_GRID);
    let layers = f32(SKY_GRID_LAYERS);
    let g = vec3<f32>(
        (at.x * 0.5 + 0.5) * n - 0.5,
        (0.5 - at.y * 0.5) * n - 0.5,
        (q.z - p.sky.y - sky_grid_floor()) / SKY_GRID_DZ - 0.5,
    );
    // above the grid: the open sky, faded in over its top layer
    let above = clamp(g.z - (layers - 1.0), 0.0, 1.0);
    if (above >= 1.0) {
        return 1.0;
    }
    let base = floor(g);
    let f = g - base;
    let most = vec3<i32>(i32(n) - 1, i32(n) - 1, SKY_GRID_LAYERS - 1);
    var sum = vec4<f32>(0.0);
    var weight = 0.0;
    for (var k = 0; k < 8; k = k + 1) {
        let o = vec3<i32>(k & 1, (k >> 1) & 1, (k >> 2) & 1);
        let c = clamp(vec3<i32>(base) + o, vec3<i32>(0), most);
        let s = textureLoad(t_sky_grid, c.xy, c.z, 0);
        let fo = vec3<f32>(o);
        let w3 = mix(vec3<f32>(1.0) - f, f, fo);
        let w = w3.x * w3.y * w3.z * select(0.0, 1.0, s.x > 0.0);
        sum = sum + s * w;
        weight = weight + w;
    }
    if (weight < 1.0e-4) {
        return 1.0;
    }
    let s = sum / weight;
    let up_open = (s.x - 1.0 / 255.0) * 255.0 / 254.0;
    let r2 = dot(wn.xy, wn.xy);
    let up = max(wn.z, 0.0) * max(wn.z, 0.0);
    var side_open = s.y;
    if (r2 > 1.0e-6) {
        side_open = s.y + ((s.z - 0.5) * wn.x + (s.w - 0.5) * wn.y) * inverseSqrt(r2);
    }
    if (up + r2 < 1.0e-4) {
        return 1.0;
    }
    let open = clamp((up * up_open + r2 * side_open) / (up + r2), 0.0, 1.0);
    return mix(mix(open, 1.0, above), 1.0, edge);
}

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
    ao = ao * sky_map_open(wp, wn);
    return vec4<f32>(safe_ao(ao), -pos.z, 0.0, 0.0);
}
