// Enhanced's sky grid (spec 009 US3, `passes/sky_map.rs`): the share of the sky the sky
// occlusion map leaves open, worked out once for a grid of points round the camera each time
// the map is drawn, so that the ambient occlusion pass reads it (eight texels) instead of
// marching the map for every pixel. Appended to the AO module (its `SsaoParams`) after the
// grid's constants (`sky_grid_consts`); drawn over the grid's columns, four layers a pass.

// The sky occlusion map: tops in the left half, undersides facing down in the right half,
// depth 0 at the top of its box.
@group(0) @binding(4) var t_sky_map: texture_depth_2d;

// The march: azimuths round the point, steps out along each (the first one a quarter of a
// metre, each the last times SKY_GROWTH: about eight metres at the last), and the sky above
// the horizon cut into elevation bands, each blocked or open.
const SKY_AZIMUTHS: i32 = 8;
const SKY_STEPS: i32 = 8;
const SKY_FIRST: f32 = 0.25;
const SKY_GROWTH: f32 = 1.65;
const SKY_BANDS: u32 = 8u;
const SKY_PI: f32 = 3.14159265;
// How far under a column's top a point is left out like one inside a solid (m): more than
// a grid layer less the 0.3 m the AO reads a surface's sky off it.
const SKY_SKIN: f32 = 0.75;

// The first layer this pass writes: a constant of each pass's pipeline. (Not the draw's
// instance: on Direct3D 12 that comes through a root constant, and the grid came out from the
// wrong layers in some frames.)
override SKY_GRID_FIRST: f32 = 0.0;

struct GridVertex {
    @builtin(position) clip: vec4<f32>,
};

// One triangle over the grid's columns.
@vertex
fn vs_sky_grid(@builtin(vertex_index) i: u32) -> GridVertex {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return GridVertex(vec4<f32>(x, y, 0.0, 1.0));
}

struct GridOut {
    @location(0) l0: vec4<f32>,
    @location(1) l1: vec4<f32>,
    @location(2) l2: vec4<f32>,
    @location(3) l3: vec4<f32>,
};

// A column of the map at `c` (map units): its solid span in height, from its underside (far
// below when nothing there faces down) to its top; none (x > y) where the column is empty.
fn sky_column(c: vec2<f32>) -> vec2<f32> {
    let texels = p.sky.w;
    let px = vec2<i32>(i32((c.x * 0.5 + 0.5) * texels), i32((0.5 - c.y * 0.5) * texels));
    let top_d = textureLoad(t_sky_map, px, 0);
    if (top_d >= 1.0) {
        return vec2<f32>(1.0, -1.0);
    }
    let under_d = textureLoad(t_sky_map, px + vec2<i32>(i32(texels), 0), 0);
    let top = p.sky.y + p.sky.z * (1.0 - 2.0 * top_d);
    // (a single surface is both: the two may differ by a rounding either way)
    var under = min(p.sky.y - p.sky.z * (1.0 - 2.0 * under_d), top);
    if (under_d >= 1.0) {
        under = -1.0e4;
    }
    return vec2<f32>(under, top);
}

// The grid's floor under the map's centre (m, whole layers): SKY_GRID_Z0, or lower when the
// lowest top within SKY_FLOOR_REACH metres of the centre (the ground round a camera high over
// it) is less than SKY_FLOOR_MARGIN over that. (From a camera high over a bus, the ground and
// the bus's roof lay under the grid, and the AO read their sky off its lowest layer, up in
// the trees' crowns: the shade under a tree came and went as the camera rose and fell.)
@fragment
fn fs_sky_floor(in: GridVertex) -> @location(0) vec4<f32> {
    let unit = p.sky_map[0][0];
    var low = 1.0e4;
    for (var j = -SKY_FLOOR_REACH; j <= SKY_FLOOR_REACH; j = j + 1) {
        for (var i = -SKY_FLOOR_REACH; i <= SKY_FLOOR_REACH; i = i + 1) {
            let col = sky_column(vec2<f32>(f32(i), f32(j)) * unit);
            if (col.x <= col.y) {
                low = min(low, col.y);
            }
        }
    }
    var floor_z = SKY_GRID_Z0;
    if (low < 1.0e3) {
        floor_z = min(floor_z, floor(low - p.sky.y - SKY_FLOOR_MARGIN));
    }
    return vec4<f32>(floor_z, 0.0, 0.0, 0.0);
}

// Each layer's point of this column: rgba the open sky for a surface facing up (r, 0 kept
// for a point inside a solid, which has no sky of its own) and, for one facing sideways,
// as a mean (g) and its swing toward +x (b) and +y (a) about one half. A column of the map
// blocks the elevations at which a ray from the point passes inside it; two blocked columns
// one after the other along a ray block what lies between them too, so that a roof is not
// seen as a row of slits.
@fragment
fn fs_sky_grid(in: GridVertex) -> GridOut {
    let n = f32(SKY_GRID);
    let at = vec2<f32>(in.clip.x / n * 2.0 - 1.0, 1.0 - in.clip.y / n * 2.0);
    // metres to map units
    let unit = p.sky_map[0][0];
    let band = SKY_PI * 0.5 / f32(SKY_BANDS);
    let own = sky_column(at);
    let floor_z = sky_grid_floor();
    var z: array<f32, 4>;
    var up: array<f32, 4>;
    var side: array<vec4<f32>, 4>;
    for (var l = 0; l < SKY_GRID_PASS; l = l + 1) {
        z[l] = p.sky.y + floor_z + (SKY_GRID_FIRST + f32(l) + 0.5) * SKY_GRID_DZ;
        up[l] = 0.0;
        side[l] = vec4<f32>(0.0);
    }
    // the bands' weights for a surface facing up and one facing along the ray's azimuth
    var w_up: array<f32, 8>;
    var w_side: array<f32, 8>;
    var total_up = 0.0;
    var total_side = 0.0;
    for (var b = 0u; b < SKY_BANDS; b = b + 1u) {
        let e = (f32(b) + 0.5) * band;
        let dw = sin(f32(b + 1u) * band) - sin(f32(b) * band);
        w_up[b] = sin(e) * dw;
        w_side[b] = cos(e) * dw;
        total_up = total_up + w_up[b];
        total_side = total_side + w_side[b];
    }
    var total_facing = vec4<f32>(0.0);
    for (var a = 0; a < SKY_AZIMUTHS; a = a + 1) {
        let phi = (f32(a) + 0.5) * 2.0 * SKY_PI / f32(SKY_AZIMUTHS);
        let dir = vec2<f32>(cos(phi), sin(phi));
        // how much a surface facing +x, -x, +y, -y sees along this azimuth
        let facing = max(vec4<f32>(dir.x, -dir.x, dir.y, -dir.y), vec4<f32>(0.0));
        total_facing = total_facing + facing * total_side;
        var blocked: array<u32, 4>;
        var prev: array<vec2<f32>, 4>;
        var had: array<bool, 4>;
        for (var l = 0; l < SKY_GRID_PASS; l = l + 1) {
            blocked[l] = 0u;
            had[l] = false;
        }
        var t = SKY_FIRST;
        for (var k = 0; k < SKY_STEPS; k = k + 1) {
            let c = at + dir * t * unit;
            if (abs(c.x) >= 1.0 || abs(c.y) >= 1.0) {
                break;
            }
            let col = sky_column(c);
            for (var l = 0; l < SKY_GRID_PASS; l = l + 1) {
                var span = vec2<f32>(-1.0);
                if (col.x <= col.y) {
                    span = vec2<f32>(atan2(col.x - z[l], t), atan2(col.y - z[l], t));
                }
                if (span.y > 0.0) {
                    if (had[l]) {
                        span = vec2<f32>(min(span.x, prev[l].x), max(span.y, prev[l].y));
                    }
                    let b0 = u32(clamp(span.x / band, 0.0, f32(SKY_BANDS) - 1.0));
                    let b1 = u32(clamp(span.y / band, 0.0, f32(SKY_BANDS) - 1.0));
                    blocked[l] = blocked[l] | (((2u << b1) - 1u) & ~((1u << b0) - 1u));
                    prev[l] = span;
                    had[l] = true;
                } else {
                    had[l] = false;
                }
            }
            t = t * SKY_GROWTH;
        }
        for (var l = 0; l < SKY_GRID_PASS; l = l + 1) {
            var open_up = 0.0;
            var open_side = 0.0;
            for (var b = 0u; b < SKY_BANDS; b = b + 1u) {
                if (((blocked[l] >> b) & 1u) == 0u) {
                    open_up = open_up + w_up[b];
                    open_side = open_side + w_side[b];
                }
            }
            up[l] = up[l] + open_up;
            side[l] = side[l] + facing * open_side;
        }
    }
    var res: array<vec4<f32>, 4>;
    for (var l = 0; l < SKY_GRID_PASS; l = l + 1) {
        // (left out too: a point less than SKY_SKIN under its column's top. The AO reads a
        // surface's sky 0.3 m off it from the layers a metre apart round that, so a point
        // so close under a top is read only for a pixel on that top, which has the sky over
        // it - and a slab, a car park's or a pavement's, has a bottom: a point under it, not
        // inside it, sees the sky only past the slab's edge, and its top came out black)
        let inside = own.x <= own.y && z[l] > min(own.x, own.y - SKY_SKIN) && z[l] < own.y;
        let u = up[l] / (total_up * f32(SKY_AZIMUTHS));
        let s = side[l] / max(total_facing, vec4<f32>(1.0e-4));
        let mean = (s.x + s.y + s.z + s.w) * 0.25;
        res[l] = select(
            vec4<f32>(1.0 / 255.0 + u * 254.0 / 255.0, mean, 0.5 + (s.x - s.y) * 0.5, 0.5 + (s.z - s.w) * 0.5),
            vec4<f32>(0.0),
            inside,
        );
    }
    return GridOut(res[0], res[1], res[2], res[3]);
}
