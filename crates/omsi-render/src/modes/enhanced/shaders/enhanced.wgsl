// Enhanced graphics: the main pass's own lighting model. Energy-conserving Lambert diffuse
// and GGX specular with Fresnel, lit by the sun (soft shadows whose penumbra grows with the
// distance to the blocker), the sky and the ground (spherical harmonics, occluded by the
// SSAO), a reflection probe of the sky for the reflections, point and spot lights falling
// off with the square of the distance, and the air in between. OMSI's material data
// decides the surface: [matl_envmap] factor x mask is how much it reflects and how smooth
// it is, the o3d specular power how rough a surface without one is, [matl_bumpmap] bends
// the normal. Everything is drawn pre-exposed into the high-range target.

@group(0) @binding(12) var t_probe: texture_cube<f32>;
// The sunlight the panes let through, seen from the sun over the close cascade's box
// (`fs_shadow_glass`): rgb the share, a the nearest pane's depth (1: no pane).
@group(0) @binding(20) var t_glass: texture_2d<f32>;

fn d_ggx(nh: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

// Height-correlated Smith visibility (G / (4 n.l n.v)).
fn v_smith(nv: f32, nl: f32, a: f32) -> f32 {
    let a2 = a * a;
    let gv = nl * sqrt(nv * nv * (1.0 - a2) + a2);
    let gl = nv * sqrt(nl * nl * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

// A diffuse surface's albedo under a film of water (n = 1.33; Lekner and Dorf 1988): the
// film lets in 1 - 0.066 of diffuse light, and of what the surface scatters back up only
// 1 - 0.472 leaves through the film's top, the rest returns to the surface.
fn wet_albedo(a: vec3<f32>) -> vec3<f32> {
    return 0.934 * a * 0.528 / (vec3<f32>(1.0) - 0.472 * a);
}

fn f_schlick(f0: vec3<f32>, c: f32) -> vec3<f32> {
    let f = pow(1.0 - clamp(c, 0.0, 1.0), 5.0);
    return f0 + (vec3<f32>(1.0) - f0) * f;
}

// The split-sum environment term (Karis' analytic fit).
fn env_brdf(f0: vec3<f32>, rough: f32, nv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = c0 * rough + c1;
    let a004 = min(r.x * r.x, pow(2.0, -9.28 * nv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + vec3<f32>(ab.y);
}

// Ambient occlusion that lets bright surfaces bounce some light back into their own
// corners (Jimenez' multi-bounce fit), so white walls do not get grey creases.
fn ao_bounce(ao: f32, albedo: vec3<f32>) -> vec3<f32> {
    let a = 2.0404 * albedo - vec3<f32>(0.3324);
    let b = -4.7951 * albedo + vec3<f32>(0.6417);
    let c = 2.7552 * albedo + vec3<f32>(0.6903);
    return max(vec3<f32>(ao), ((a * ao + b) * ao + c) * ao);
}

// World direction to the probe's cube coordinates (and back: the swap is its own inverse).
fn to_cube(d: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(d.x, d.z, d.y);
}

// What a raindrop on a pane shows (`rain_light`): the sky probe that way, blurred a little
// by the drop's small lens, and low down the street's light in place of the probe's
// horizon (see the reflections in `shade_enhanced`).
fn rain_env_enhanced(d: vec3<f32>, lod: f32) -> vec3<f32> {
    let e = textureSampleLevel(t_probe, s_lin, to_cube(d), lod).rgb * enh.fog_color.w;
    let surround = enh.fog_color.rgb * (0.25 / 0.9);
    return mix(surround, e, smoothstep(-0.05, 0.35, d.z));
}

// A fixed, deterministic PCF kernel (shader.wgsl's SHADOW_OFFSETS). The old PCSS blocker
// search was unstable for alpha-tested foliage: a few leaves entering or leaving its
// 12-sample search changed the penumbra radius, producing checkerboard patches and
// camera-driven strips. The offsets are fixed in shadow-map space, so the only thing that
// can change is the actual caster. `thin`: foliage, whose normals OMSI points up for even
// lighting - no receiver plane can be taken from them, a leaf compares at its own depth.
fn sun_shadow_cascades(world_in: vec3<f32>, n: vec3<f32>, thin: bool) -> f32 {
    if (camera.shadow.x < 0.5) {
        return 1.0;
    }
    // (half a metre towards the sun for a leaf, as in `sun_shadow`)
    let world = world_in + select(vec3<f32>(0.0), camera.sun_dir.xyz * 0.5, thin);
    let ndl = clamp(dot(n, camera.sun_dir.xyz), 0.0, 1.0);
    // (a veil of high cloud spreads the sun into an aureole a few degrees wide: the light
    // comes from a larger source, and the shadow's edge widens with it)
    let texel = camera.shadow.y * (1.0 + 3.0 * enh.cloud_sun[1].w);
    let close = shadow_close(world, n, ndl, thin);
    if (close.y >= 0.999) {
        return close.x;
    }
    let near_lp = camera.light_view_proj * vec4<f32>(world + shadow_push_near(n, ndl), 1.0);
    let near_uv = vec2<f32>(near_lp.x * 0.5 + 0.5, 0.5 - near_lp.y * 0.5);
    let near_edge = max(abs(near_uv.x - 0.5), abs(near_uv.y - 0.5));
    let near_valid = near_edge < 0.48 && near_lp.z >= 0.0 && near_lp.z <= 1.0;
    var near_slope = shadow_receiver_slope(camera.light_view_proj, n);
    var far_slope = shadow_receiver_slope(camera.light_view_proj_far, n);
    if (thin) {
        near_slope = vec2<f32>(0.0);
        far_slope = vec2<f32>(0.0);
    }
    // Blend cascades by radial distance, not by the near map's projected square.  The
    // projected-edge test made the blend factor change when the camera moved sideways or
    // turned, even for a stationary receiver; that reads as a full shadow shimmer at the
    // cascade boundary.  The light boxes still validate coverage above, while this gives
    // the overlap a camera-centred, continuous transition.
    let radial = distance(world, camera.cam_pos.xyz);
    let near_weight = select(
        0.0,
        1.0 - smoothstep(camera.shadow.z * 0.62, camera.shadow.z * 0.92, radial),
        near_valid,
    );
    // Each cascade is filtered only where it counts: sampling both everywhere (32 compares
    // a pixel) halved the enhanced picture's frame rate against shadows off.
    var near_value = 1.0;
    if (near_weight > 0.001) {
        near_value = shadow_pcf_near(near_uv, near_lp.z, near_slope, texel);
    }
    near_value = mix(near_value, close.x, close.y);
    if (near_weight >= 0.999) {
        return near_value;
    }
    let flp = camera.light_view_proj_far * vec4<f32>(world + shadow_push_far(n, ndl), 1.0);
    let fuv = vec2<f32>(flp.x * 0.5 + 0.5, 0.5 - flp.y * 0.5);
    let far_valid = fuv.x >= 0.0 && fuv.x <= 1.0 && fuv.y >= 0.0 && fuv.y <= 1.0 && flp.z >= 0.0 && flp.z <= 1.0;
    var far_safe = 1.0;
    if (far_valid) {
        let far_value = shadow_pcf_far(fuv, flp.z, far_slope, texel);
        let far_edge = max(abs(fuv.x - 0.5), abs(fuv.y - 0.5));
        far_safe = mix(1.0, far_value, clamp((0.5 - far_edge) * 12.0, 0.0, 1.0));
    }
    return mix(far_safe, near_value, near_weight);
}

// How much of the sun the panes between the point and the sun let through (1: none in the
// way): the transmission map holds the nearest pane over each texel of the close cascade's
// box, and counts for a point only when the pane is nearer to the sun than the point. A few
// taps soften the edge, as the shadow's do; the effect fades out with the distance as the
// close cascade does.
fn glass_sun(world: vec3<f32>) -> f32 {
    let range = camera.flags.w;
    if (camera.glass.x < 0.5 || range <= 0.0) {
        return 1.0;
    }
    let radial = distance(world, camera.cam_pos.xyz);
    let w = 1.0 - smoothstep(range * 0.6, range * 0.9, radial);
    if (w <= 0.001) {
        return 1.0;
    }
    let lp = camera.light_view_proj_close * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(lp.x * 0.5 + 0.5, 0.5 - lp.y * 0.5);
    if (max(abs(uv.x - 0.5), abs(uv.y - 0.5)) >= 0.48 || lp.z < 0.0 || lp.z > 1.0) {
        return 1.0;
    }
    let size = camera.glass.y;
    // (a pane is in front when it is nearer the sun by more than a hand's breadth)
    let behind = lp.z - 0.15 / SHADOW_DEPTH_RANGE;
    // A 3x3 box of texels slid with the point (the box blended bilinearly between texel
    // centres: 4x4 loads, weights (1 - f, 1, 1, f) / 3 a side). The box taken around the
    // texel the point fell in stood still across each 6 cm texel and then jumped: the pane's
    // shade on a seat or the floor near the camera was a staircase of 6 cm steps.
    let p = uv * size - 0.5;
    let base = vec2<i32>(floor(p));
    let f = p - floor(p);
    var wx = array<f32, 4>(1.0 - f.x, 1.0, 1.0, f.x);
    var wy = array<f32, 4>(1.0 - f.y, 1.0, 1.0, f.y);
    let last = vec2<i32>(i32(size) - 1);
    var sum = 0.0;
    for (var y = 0; y < 4; y = y + 1) {
        for (var x = 0; x < 4; x = x + 1) {
            let g = textureLoad(t_glass, clamp(base + vec2<i32>(x - 1, y - 1), vec2<i32>(0), last), 0);
            let share = select(1.0, dot(g.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), behind > g.a);
            sum = sum + share * wx[x] * wy[y];
        }
    }
    return mix(1.0, sum / 9.0, w);
}

// The sun's soft shadow at a point: the cascades' shadow of what is solid, and the dimming
// of the panes in the way.
fn sun_shadow_soft(world_in: vec3<f32>, n: vec3<f32>, thin: bool) -> f32 {
    return sun_shadow_cascades(world_in, n, thin) * glass_sun(world_in);
}

// The sun's shadow at a point by one compare in the finest cascade that holds it (the close
// one, else the near one; lit beyond): for glass (see fs_enhanced).
fn sun_shadow_hard(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (camera.shadow.x < 0.5) {
        return 1.0;
    }
    let ndl = clamp(dot(n, camera.sun_dir.xyz), 0.0, 1.0);
    let range = camera.flags.w;
    if (range > 0.0 && distance(world, camera.cam_pos.xyz) < range * 0.75) {
        let lp = camera.light_view_proj_close * vec4<f32>(world + shadow_push_close(n, ndl), 1.0);
        let uv = vec2<f32>(lp.x * 0.5 + 0.5, 0.5 - lp.y * 0.5);
        if (max(abs(uv.x - 0.5), abs(uv.y - 0.5)) < 0.48 && lp.z >= 0.0 && lp.z <= 1.0) {
            let scale = select(1.0, camera.post.w, camera.post.w > 0.0);
            let a = vec2<f32>(uv.x * 0.5 * scale + 0.5, uv.y * scale);
            return textureSampleCompareLevel(t_shadow, s_shadow, a, lp.z - SHADOW_BIAS_CLOSE / SHADOW_DEPTH_RANGE);
        }
    }
    let lp = camera.light_view_proj * vec4<f32>(world + shadow_push_near(n, ndl), 1.0);
    let uv = vec2<f32>(lp.x * 0.5 + 0.5, 0.5 - lp.y * 0.5);
    if (max(abs(uv.x - 0.5), abs(uv.y - 0.5)) < 0.48 && lp.z >= 0.0 && lp.z <= 1.0) {
        return textureSampleCompareLevel(t_shadow, s_shadow, vec2<f32>(uv.x * 0.5, uv.y), lp.z - SHADOW_BIAS_NEAR / SHADOW_DEPTH_RANGE);
    }
    return 1.0;
}

// What a surface reflects and scatters: diffuse albedo, specular colour at normal
// incidence, perceptual roughness.
struct Surface {
    albedo: vec3<f32>,
    f0: vec3<f32>,
    rough: f32,
};

// How much of street lamp `li` reaches the point (1 for a lamp without a shadow map): its
// map is one of the tiles under the far shadow map (lib.rs `LampShadow`), looking down from
// the lamp's head; a few taps of it soften the edge, as the lamp's glowing bowl does.
fn lamp_shadow_at(li: u32, p: vec3<f32>, n: vec3<f32>, thin: bool) -> f32 {
    var k = 4u;
    for (var j = 0u; j < 4u; j = j + 1u) {
        if (camera.lamp_shadow[j] >= 0.0 && u32(camera.lamp_shadow[j]) == li) {
            k = j;
        }
    }
    if (k > 3u) {
        return 1.0;
    }
    let d = distance(p, lights[li].pos.xyz);
    // (off the surface by a texel or so of the map there; a leaf card towards the lamp)
    let off = select(n * (0.03 + 0.012 * d), normalize(lights[li].pos.xyz - p) * 0.3, thin);
    let q = camera.lamp_view_proj[k] * vec4<f32>(p + off, 1.0);
    if (q.w <= 0.0) {
        return 1.0;
    }
    let ndc = q.xyz / q.w;
    if (abs(ndc.x) >= 1.0 || abs(ndc.y) >= 1.0 || ndc.z >= 1.0 || ndc.z <= 0.0) {
        return 1.0;
    }
    let tuv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let dims = vec2<f32>(textureDimensions(t_shadow_far));
    let tile = dims.x * 0.25;
    // (the tile's texels in the atlas's terms, kept a texel off its edges)
    let tx = clamp(tuv * tile, vec2<f32>(1.5), vec2<f32>(tile - 1.5));
    let base = vec2<f32>(f32(k) * tile, dims.x) + tx;
    var sum = 0.0;
    for (var y = -1; y <= 1; y = y + 1) {
        for (var x = -1; x <= 1; x = x + 1) {
            let a = (base + vec2<f32>(f32(x), f32(y)) * 1.25) / dims;
            sum = sum + textureSampleCompareLevel(t_shadow_far, s_shadow, a, ndc.z - 0.00002);
        }
    }
    return sum / 9.0;
}

// The point and spot lights of the pixel's grid cell: diffuse and specular.
// `thin`: foliage, lit from whichever side the lamp is on (see the sun below).
fn lamp_light(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, sf: Surface, thin: bool, shadows: bool) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    // the lamps' light on the ground round the point (a horizontal surface's, unshadowed:
    // the ground the point looks down at is wider than its own shadow)
    var ground_e = vec3<f32>(0.0);

    let cell = camera.light_grid.z;
    let side = u32(camera.light_grid.w);
    if (cell <= 0.0 || side == 0u) {
        return sum;
    }
    let f = (p.xy - camera.light_grid.xy) / cell;
    let x = i32(floor(f.x));
    let y = i32(floor(f.y));
    if (x < 0 || y < 0 || x >= i32(side) || y >= i32(side)) {
        return sum;
    }
    let a = max(sf.rough * sf.rough, 0.02);
    let nv = max(dot(n, v), 1e-4);
    let base = (u32(y) * side + u32(x)) * CELL_CAP;
    for (var j = 0u; j < CELL_CAP; j = j + 1u) {
        let li = grid[base + j];
        if (li == 0xffffffffu) {
            break;
        }
        let l = lights[li];
        let d = l.pos.xyz - p;
        let dist2 = dot(d, d);
        // (pos.w is 0 on a spot light, which the vanilla shader is to pass by)
        let range = l.extra.w;
        if (dist2 >= range * range) {
            continue;
        }
        let dist = sqrt(dist2);
        let ld = d / max(dist, 1e-3);
        // inverse-square beyond the core with a soft knee at it, not flat within it; windowed to zero at
        // the range so the grid cut-off does not show
        var core = l.extra.y;
        if (core <= 0.0) {
            core = range * 0.125;
        }
        let q = dist2 / (range * range);
        let window = (1.0 - q * q) * (1.0 - q * q);
        var e = core * core / sqrt(dist2 * dist2 + core * core * core * core) * window;
        if (l.extra.z != 0.0) {
            e = headlamp(-ld, l.dir.xyz, l.extra.z > 0.0) / max(dist2, 0.3) * window;
        } else if (l.dir.w > -1.5) {
            let cd = dot(-ld, l.dir.xyz);
            e = e * smoothstep(l.dir.w, l.extra.x, cd);
        } else if (l.dir.z < -0.5) {
            // a lamp in a housing (a street lamp's head, a platform's light): its reflector
            // sends the light down and out, its housing keeps it from the sky - a few per
            // cent above its horizon, what the bowl and the pole scatter (the upward light
            // ratio of road lighting, EN 13201 / CIE 115). Shining evenly every way, every
            // lamp lit the crowns of the trees and the upper floors over it as brightly
            // as the street.
            e = e * (0.05 + 0.95 * smoothstep(-0.1, 0.3, ld.z));
        }
        if (e <= 0.0) {
            continue;
        }
        var irr = l.color.rgb * l.color.w * enh.lights.y * e;
        let nl = dot(n, ld);
        ground_e = ground_e + irr * max(ld.z, 0.0);
        // the lamps' own shadow maps (the few lighting the view most, see `lamp_shadow_at`)
        if (shadows) {
            irr = irr * lamp_shadow_at(li, p, n, thin);
        }
        if (thin) {
            // a headlamp skims the grass: it lights the tips, not a crown's every side
            let wrap = select(0.45 + 0.25 * nl, 0.15 + 0.6 * max(nl, 0.0), l.extra.z != 0.0);
            sum = sum + irr * wrap * sf.albedo / PI;
            continue;
        }
        if (nl <= 0.0) {
            continue;
        }
        let h = normalize(ld + v);
        let spec = d_ggx(max(dot(n, h), 0.0), a) * v_smith(nv, nl, a) * f_schlick(sf.f0, dot(v, h));
        sum = sum + irr * nl * (sf.albedo / PI + spec);
    }
    // What the lit ground throws back up: a diffuse reflector of the street's albedo (asphalt
    // and paving about 0.18, under water darker, fresh snow 0.75), seen by a surface over the
    // lower half of its view, (1 - n.z) / 2 of it - a wall half, the underside of a shelter's
    // roof all, the ground itself nothing. Without it the lamps lit only what faces them, and
    // a facade or a bus's flank beside a lit street stood black.
    let snow = clamp(enh.weather.y, 0.0, 1.0);
    let rho = mix(0.18, 0.75, snow) * mix(1.0, 0.6, clamp(enh.weather.x, 0.0, 1.0) * (1.0 - snow));
    let seen = select((1.0 - clamp(n.z, -1.0, 1.0)) * 0.5, 0.5, thin);
    sum = sum + ground_e * rho * seen * sf.albedo / PI;
    return sum;
}

// The vehicles' sky volumes (`lighting::vehicle_sky`): per vehicle type a grid of how much
// of the sky each point round and inside it sees through its glass, and per vehicle a record
// of where it stands and how much light its inside throws back; and the record of each draw
// entry (0xffffffff: none, the open sky).
@group(0) @binding(22) var<storage, read> vehicle_sky: array<u32>;
@group(0) @binding(23) var<storage, read> sky_entries: array<u32>;

struct VehicleSky {
    // the sky's and the ground's light on the surface, after what the vehicle hides of them
    e: vec3<f32>,
    // the share of that light the surface still gets (1 in the open)
    open: f32,
    // 1 well inside a vehicle's shell, 0 outside it
    inside: f32,
    // the light the vehicle's inside throws back onto the surface
    bounce: vec3<f32>,
};

fn sky_word(i: u32) -> f32 {
    return bitcast<f32>(vehicle_sky[i]);
}

// What a vehicle's grid says of a surface at `world` facing `n`, drawn by draw entry
// `entry`: none (`found` false, the open sky) where the entry belongs to no vehicle or the
// point lies outside its grid; else the grid's visibility `v` and mean open direction `m`
// (blended between the eight nearest cells), plus what each of the vehicle's open moving
// parts (doors, windows: record word 19, how far each stands open) lets in, give the share the surface gets, `v + 2 m.n` (the
// first two orders of the visibility's harmonics against the cosine), shown at the chosen
// strength, the direction bent towards the openings, and how closed round the point is.
// (Reads the volume alone: the plain shading of the mirrors asks it too.)
struct SkyShare {
    found: bool,
    open: f32,
    bend: vec3<f32>,
    enclosure: f32,
    // the record's first word
    record: u32,
};

fn vehicle_sky_share(world: vec3<f32>, n: vec3<f32>, entry: u32) -> SkyShare {
    var out: SkyShare;
    out.found = false;
    out.open = 1.0;
    out.bend = vec3<f32>(0.0);
    out.enclosure = 0.0;
    out.record = 0u;
    // (the table has an entry for every draw entry: it is written beside their parameters)
    let rec = sky_entries[entry];
    if (rec == 0xffffffffu || rec >= vehicle_sky[1]) {
        return out;
    }
    let r = vehicle_sky[0] + rec * 20u;
    let dw = vehicle_sky[r + 12u];
    if (dw == 0u) {
        return out;
    }
    let dims = vec3<u32>(dw & 2047u, (dw >> 11u) & 2047u, dw >> 22u);
    let r0 = vec4<f32>(sky_word(r), sky_word(r + 1u), sky_word(r + 2u), sky_word(r + 3u));
    let r1 = vec4<f32>(sky_word(r + 4u), sky_word(r + 5u), sky_word(r + 6u), sky_word(r + 7u));
    let r2 = vec4<f32>(sky_word(r + 8u), sky_word(r + 9u), sky_word(r + 10u), sky_word(r + 11u));
    let w4 = vec4<f32>(world, 1.0);
    // read one cell off the surface along its normal: the cells the surface cuts through mix both
    // sides of it (under a floor is open air)
    // (the rows are a cell's inverse long: the normal in grid units is them times a cell)
    let cell = 1.0 / max(length(r0.xyz), 1e-6);
    let lift = vec3<f32>(dot(r0.xyz, n), dot(r1.xyz, n), dot(r2.xyz, n)) * cell;
    let g = vec3<f32>(dot(r0, w4), dot(r1, w4), dot(r2, w4)) + lift - vec3<f32>(0.5);
    let fd = vec3<f32>(dims);
    if (any(g < vec3<f32>(-0.5)) || any(g > fd - vec3<f32>(0.5))) {
        return out;
    }
    let gc = clamp(g, vec3<f32>(0.0), fd - vec3<f32>(1.0));
    let b = floor(gc);
    let f = gc - b;
    let bi = vec3<u32>(b);
    let off = vehicle_sky[r + 13u];
    let ow = vehicle_sky[r + 19u];
    let opening = vec4<f32>(
        f32(ow & 255u), f32((ow >> 8u) & 255u), f32((ow >> 16u) & 255u), f32(ow >> 24u)
    ) / 255.0;
    var v = 0.0;
    var v_clear = 0.0;
    var enc = 0.0;
    var z2 = 0.0;
    var m = vec3<f32>(0.0);
    for (var c = 0u; c < 8u; c = c + 1u) {
        let o = vec3<u32>(c & 1u, (c >> 1u) & 1u, (c >> 2u) & 1u);
        let q = min(bi + o, dims - vec3<u32>(1u));
        let fo = vec3<f32>(o);
        let wv = mix(vec3<f32>(1.0) - f, f, fo);
        let w = wv.x * wv.y * wv.z;
        // four words a cell (`pack_cell`)
        let at = off + 4u * (q.x + dims.x * (q.y + dims.y * q.z));
        let w0 = vehicle_sky[at];
        let w1 = vehicle_sky[at + 1u];
        v = v + w * f32(w0 & 4095u) / 4095.0;
        v_clear = v_clear + w * f32(vehicle_sky[at + 3u] & 4095u) / 4095.0;
        if (ow != 0u) {
            let w2 = vehicle_sky[at + 2u];
            let opened = vec4<f32>(
                f32(w2 & 255u), f32((w2 >> 8u) & 255u), f32((w2 >> 16u) & 255u), f32(w2 >> 24u)
            ) / 255.0;
            // (an open part takes its pane away as well)
            let gain = w * dot(opened, opening);
            v = v + gain;
            v_clear = v_clear + gain;
        }
        enc = enc + w * f32((w0 >> 12u) & 255u) / 255.0;
        z2 = z2 + w * (f32(w0 >> 20u) / 4095.0 * 1.5 - 0.5);
        let mq = vec3<f32>(f32(w1 & 1023u), f32((w1 >> 10u) & 1023u), f32((w1 >> 20u) & 1023u));
        m = m + w * (mq - vec3<f32>(511.0)) / 1022.0;
    }
    // the grid's axes in the world, a cell long each
    let mw = (r0.xyz * m.x + r1.xyz * m.y + r2.xyz * m.z) * cell;
    // the open share seen by the face: the first band plus the second's zonal term round the
    // vehicle's up axis (`Cell`)
    let nz = dot(n, r2.xyz) * cell;
    let share = clamp(v + 2.0 * dot(mw, n) + 1.25 * z2 * (1.5 * nz * nz - 0.5), 0.0, 1.0);
    out.found = true;
    // shown at the chosen strength (`DARKENING`, header word 3; 1 the share as baked, 0.15 the
    // default: the eye in a saloon is adapted to it, not to the street's light outside) - the
    // darkening by the body, the seats and the roof; what the glass takes off (`v` against
    // `v_clear`, the share with every pane clear) is kept whole, so a light glazing lets in
    // more than a dark one by as much as its panes say (FR-015)
    let through = clamp(v / max(v_clear, 1e-4), 0.0, 1.0);
    let blocked = clamp(share / max(through, 1e-4), 0.0, 1.0);
    out.open = pow(max(blocked, 1e-4), sky_word(3u)) * select(1.0, through, v_clear > 1e-3);
    out.bend = 2.0 * mw;
    out.enclosure = enc;
    out.record = r;
    return out;
}

// The sky light on a surface at `world` facing `n`, drawn by draw entry `entry`: the open
// sky's (`sh_irradiance`) where the grid has nothing to say (`vehicle_sky_share`); else the
// share it gets, seen along the direction bent towards the openings, and the record adds
// what the inside throws back, on what is inside the shell in the measure it sees no sky
// itself.
fn vehicle_sky_at(world: vec3<f32>, n: vec3<f32>, entry: u32) -> VehicleSky {
    var out: VehicleSky;
    out.e = sh_irradiance(n);
    out.open = 1.0;
    out.inside = 0.0;
    out.bounce = vec3<f32>(0.0);
    let s = vehicle_sky_share(world, n, entry);
    if (!s.found) {
        return out;
    }
    let vn = s.open;
    let r = s.record;
    out.e = sh_irradiance(safe_normal(n + s.bend)) * vn;
    out.open = vn;
    out.inside = smoothstep(0.7, 0.95, s.enclosure);
    let cs = sky_word(r + 14u);
    let ck = sky_word(r + 15u);
    var sun = vec3<f32>(0.0);
    if (cs > 0.0 && enh.lights.w > 0.0) {
        let probe = vec3<f32>(sky_word(r + 16u), sky_word(r + 17u), sky_word(r + 18u));
        sun = enh.sun_open.rgb * sun_shadow_hard(probe, vec3<f32>(0.0, 0.0, 1.0)) * cloud_shade_at(probe);
    }
    let avg_e = enh.fog_color.rgb * (PI / 0.9);
    out.bounce = (sun * cs + avg_e * ck) * out.inside * (1.0 - vn);
    return out;
}

// The plain shading's share of the sky a surface sees (`shade_vanilla`, the mirrors drawn
// plainly): inside a vehicle, what its sky volume lets in, as the Enhanced shading has it.
fn mode_sky_share(world: vec3<f32>, n: vec3<f32>, entry: u32) -> f32 {
    return vehicle_sky_share(world, n, entry).open;
}

/// The mip level a pixel's footprint asks for, in levels of the texture whose size is
/// `texels` (the usual `log2` of the larger derivative, held at 0 and up). An LED panel is
/// sampled with this, held at `enh.led.y` (`Lighting::led_mips`): 0 point-samples it, which
/// is the sharpest and shimmers worst - a regular dot grid is the worst case for a point
/// sample - and every level the chain is allowed to take is a 2x2 average that a point
/// sample of the level below does not have. (The derivatives have to be taken in uniform
/// control flow: the panels are per draw, so a call inside the material's branch is not.)
fn led_lod(uv: vec2<f32>, texels: vec2<f32>) -> f32 {
    let dx = dpdx(uv) * texels;
    let dy = dpdy(uv) * texels;
    return max(0.5 * log2(max(dot(dx, dx), dot(dy, dy))), 0.0);
}

// A tangent-space normal `tn` (a PBR normal map's) turned into the world about the
// surface normal `n`, with the tangent frame taken from how the position and the uv change
// across the pixel (no tangents in OMSI's meshes). `tn.y` down the texture, as Direct3D's
// normal maps have it.
fn perturb_normal(n: vec3<f32>, p: vec3<f32>, uv: vec2<f32>, tn: vec3<f32>) -> vec3<f32> {
    let dp1 = dpdx(p);
    let dp2 = dpdy(p);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let m = max(dot(t, t), dot(b, b));
    if (m < 1e-20) {
        return n;
    }
    let k = inverseSqrt(m);
    return safe_normal(t * k * tn.x + b * k * tn.y + n * max(tn.z, 0.05));
}

@fragment
fn fs_enhanced(in: FsIn) -> EnhancedOut {
    var puddle_weight = vec2<f32>(0.0);
    let c = shade_enhanced(in, &puddle_weight, false, camera.cam_pos.xyz);
    let screen = material.flags.x > 0.5;
    // an LED panel's dots stay in the glow's source (`post.wgsl`), the other screens'
    // letters stay out of it
    let led = select(0.0, 1.0, material.emissive.w < -1.5);
    var out: EnhancedOut;
    out.color = c;
    // The sub-0.5 range of g carries water's occluded sky weight; LED detection uses
    // step(0.5, g). This keeps scene hits independent of sky ambient occlusion.
    // A vehicle's shadow is light blocked from the road, not a new dry surface. Its
    // colour still blends normally, but it must preserve the road's reflection mask.
    let coverage = select(select(c.a, 1.0, screen), 0.0, in.params2.w > 1.5);
    // (r under 0.5: how much light the player's bus's misted glass scatters there, for the
    // tone mapping's blur - post.wgsl `misted`. The mask is blended by the coverage, so the
    // share is divided by it to land as MIST_MASK x the share over what lies behind;
    // a misted pane's coverage is at least half its share, see `shade_enhanced`)
    let mist = select(0.0, glass_fog * MIST_MASK / max(coverage, 1e-3), glass_fog > 0.001);
    out.mask = vec4<f32>(select(min(mist, 0.49), 1.0, screen), max(led, puddle_weight.y * 0.49), puddle_weight.x, coverage);
    return out;
}

// A self-lit picture (a display, a light-mapped surface lit fully) at its own colour after
// the tone curve (post.wgsl `natural_tone`): it bleaches what is brighter than its knee -
// a display's yellow-green text came out olive - and gives the middle tones the contrast
// of `enh.debug.w` about mid grey. So the colour is kept under the knee and the contrast
// undone in advance (with the small black offset the text has always been drawn with).
// A display's own brightness for the light round it: as a bus's screens dim at night, to
// 15 % of the day's, and never lifted over their own colour by the dark-adapted metering.
fn display_dim(lift: f32) -> f32 {
    let night = clamp(camera.sun_color.w, 0.0, 1.0);
    return mix(lift, min(lift, 1.0) * 0.15, night);
}

fn display_level(t: vec3<f32>) -> vec3<f32> {
    let peak = max(t.r, max(t.g, t.b));
    let tk = t * min(1.0, 0.64 / max(peak, 1e-3));
    let c = max(enh.debug.w, 1.0);
    let x = 0.18 * pow(tk / 0.18 + vec3<f32>(1e-7), vec3<f32>(1.0 / c));
    return x + 0.04 * smoothstep(vec3<f32>(0.0), vec3<f32>(0.08), x);
}

// How much of the light crossing the player's bus's pane at `world` (facing `n`) its
// condensation scatters (0..1): 1 - e^-depth of the windscreen's, the side windows' or the
// rear window's film (enh.condensation, optical depths from omsi-app condensation.rs), the
// film heavier low down, where the glass is coldest, and in patches; on the windscreen
// cleared in a widening fan above the defroster. Drawn on the panes the model covers with a
// rain film (`[alphascale] Rain_Window_...`) of the player's vehicle, every section of it:
// those are its windows. (Taken by where a glass surface lay in the leading section's box,
// it misted the hub caps by the box's flanks and none of an articulated bus's rear section,
// and a curved windscreen showed a straight edge where it crossed the box's front band.)
// The pane is told apart by the way it faces in the vehicle's frame: forwards in the front
// half the windscreen, backwards the rear window, else a side window.
var<private> glass_fog: f32;
// The screen mask's r for a pane scattering all the light (post.wgsl `MIST_MASK`).
const MIST_MASK: f32 = 0.24;
fn pane_condensation(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (camera.inside_c.w < 0.5) {
        return 0.0;
    }
    let l = fn_box_local(world);
    let h = camera.inside_b.yzw;
    let fz = l.z / max(h.z, 0.1);
    // (the normal turned into the vehicle's frame as `fn_box_local` turns a point)
    let along = n.x * camera.inside_a.w + n.y * camera.inside_b.x;
    let lengthwise = abs(along) > 0.7;
    let front = lengthwise && l.y > 0.0;
    var f = enh.condensation.y;
    if (front) {
        f = enh.condensation.x;
    } else if (lengthwise) {
        f = enh.condensation.z;
    }
    if (f <= 0.001) {
        return 0.0;
    }
    // (cold low down and along the frames; patches of a hand's breadth)
    let low = mix(1.2, 0.8, clamp(fz * 0.5 + 0.5, 0.0, 1.0));
    let q = select(vec2<f32>(l.y, l.z), vec2<f32>(l.x, l.z), lengthwise) * 4.0;
    let cq = floor(q);
    let fq = q - cq;
    let w = fq * fq * (3.0 - 2.0 * fq);
    let hh = fract(sin(vec4<f32>(dot(cq, vec2<f32>(12.9898, 78.233)), dot(cq + vec2<f32>(1.0, 0.0), vec2<f32>(12.9898, 78.233)), dot(cq + vec2<f32>(0.0, 1.0), vec2<f32>(12.9898, 78.233)), dot(cq + vec2<f32>(1.0, 1.0), vec2<f32>(12.9898, 78.233)))) * 43758.547);
    let patchy = mix(mix(hh.x, hh.y, w.x), mix(hh.z, hh.w, w.x), w.y);
    var amount = 1.0 - exp(-f * low * (0.75 + 0.5 * patchy));
    if (front) {
        // the defroster's warm air clears a fan from the bottom of the windscreen
        let d = length(vec2<f32>(l.x / max(h.x, 0.1), (fz + 0.2) * 1.6));
        let clear = 1.0 - smoothstep(enh.condensation.w * 1.3 - 0.25, enh.condensation.w * 1.3, d);
        amount = amount * (1.0 - clear * step(0.02, enh.condensation.w));
    }
    return amount;
}

// --- the clouds' shade map (sky/cloud_shade.rs): the share of the sun's light that gets through
// the cloud layer to a point, read along the light's way from the point to the layer's base.
// The map lies on that base round a centre in the clouds' frame (world modulo 70 km, as
// `cloud_ground` has it), drawn some time ago: the clouds have drifted `enh.cloud_layer.zw`
// since, which moves where the shape is. A point inside the layer sees the part of it above
// (the more of the layer is above, the more of the shade); its border blends to the mean.
@group(0) @binding(21) var t_cloud_shade: texture_2d<f32>;

fn cloud_map_texel(uv: vec2<f32>) -> f32 {
    return textureSampleLevel(t_cloud_shade, s_lin, uv, 0.0).r;
}

const CLOUD_MAP_SIZE: f32 = 12000.0;
const CLOUD_MAP_PERIOD: f32 = 70000.0;

// The map's light: 1 in `cloud_shade.w` for the sun, 2 for the moon (by night).
fn cloud_shade_at(world: vec3<f32>) -> f32 {
    if (enh.cloud_shade.w < 0.5 || enh.cloud_shade.w > 1.5) {
        return 1.0;
    }
    return cloud_shade_along(world, camera.sun_dir.xyz);
}

fn cloud_moon_shade_at(world: vec3<f32>) -> f32 {
    if (enh.cloud_shade.w < 1.5) {
        return 1.0;
    }
    return cloud_shade_along(world, enh.moon.xyz);
}

fn cloud_shade_along(world: vec3<f32>, s: vec3<f32>) -> f32 {
    if (s.z <= 0.02) {
        return 1.0;
    }
    let base = enh.cloud_layer.x;
    let top = enh.cloud_layer.y;
    // above the layer there is nothing between the point and the sun
    let inside = clamp((top - world.z) / (top - base), 0.0, 1.0);
    if (inside <= 0.0) {
        return 1.0;
    }
    let way = max(base - world.z, 0.0) / s.z;
    let q = world.xy + camera.world_origin.zw + enh.cloud_layer.zw + s.xy * way;
    var d = q - enh.cloud_shade.xy;
    d = d - CLOUD_MAP_PERIOD * round(d / CLOUD_MAP_PERIOD);
    let uv = d / CLOUD_MAP_SIZE + vec2<f32>(0.5);
    let edge = max(abs(uv.x - 0.5), abs(uv.y - 0.5)) * 2.0;
    let t = cloud_map_texel(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)));
    let lit = mix(t, enh.cloud_shade.z, smoothstep(0.9, 1.0, edge));
    let heaps = select(pow(lit, inside), lit, inside >= 1.0);
    // (a closed deck, the weather's or the one rain draws, takes the sun from every place: all
    // it leaves is the share the sky's own light under it gives, `CLOSED_DECK_LIGHT`)
    return mix(heaps, min(heaps, 0.03), enh.weather.w);
}

fn shade_enhanced(in: FsIn, puddle_weight: ptr<function, vec2<f32>>, capture: bool, eye: vec3<f32>) -> vec4<f32> {
    if (material.emissive.w > 1.5) {
        // a pane's film of water: drops, not the sliding texture (see `rain_glass`), each a
        // lens that mirrors the sky probe and shows it upside down through itself
        let v = camera.cam_pos.xyz - in.world;
        let vn = normalize(v);
        let in_cab = inside_vehicle(camera.cam_pos.xyz) * near_player_vehicle(in.world) > 0.5;
        let g = rain_glass(in.world, in.uv - in.params.zw, in.normal, in.params.x, camera.post.y, in_cab);
        let through = rain_through(g, vn);
        let valid = dot(through, through) > 1e-4;
        // (the picture behind is as the HDR pass drew it: exposed already)
        let seen = select(vec3<f32>(0.0), rain_behind(in.world, through, rain_env_enhanced(normalize(select(g.out, through, valid)), 2.0), 1.0 / max(enh.exposure.x, 1e-6)), valid);
        let mirrored = rain_env_enhanced(reflect(-vn, g.n), 1.0);
        let d = rain_light(g, vn, through, mirrored, seen, sh_irradiance(g.out) / PI * 0.9, enh.sun.rgb / PI);
        let aer = air(-normalize(v), fog_distance(in.world), camera.cam_pos.z - enh.fog.z, in.world.z - enh.fog.z);
        // (the drops give way to their average further off: see `rain_glass`)
        let pre = enh.exposure.x;
        var c = d.rgb * pre;
        var a = d.a;
        // the condensation on the inside of the pane under the film (omsi-app
        // condensation.rs): a film of droplets, each many wavelengths wide, takes twice its
        // shadow out of the light (the extinction paradox): half of what it scatters is
        // diffracted a degree or two forward - what lies behind goes soft, in the tone
        // mapping (post.wgsl `misted`) - and half is refracted and reflected every way, a
        // milky veil lit by the street through the glass and, the part the droplets send
        // back, by the cabin (of the widely scattered half some 30 % goes back: a fully
        // misted pane sends some 15 % of the light back, Briscoe and Galvin 1991)
        let fog = select(0.0, pane_condensation(in.world, in.normal), in.params.y > 1.5);
        glass_fog = fog;
        if (fog > 0.001) {
            let back = 0.3;
            let avg_e = enh.fog_color.rgb * (PI / 0.9);
            let lit_street = avg_e / PI * pre;
            // (the cabin's side of the pane: the light of the vehicle's inside there)
            let cab = vehicle_sky_at(in.world, -g.out, in.entry);
            let lit_cabin = (cab.e + cab.bounce) / PI * pre + interior_lamps(in.world, g.out, in.params2.z);
            let milky = lit_street * (1.0 - back) + lit_cabin * back;
            let veil = 0.5 * fog;
            let a2 = a + (1.0 - a) * veil;
            c = (c * a * (1.0 - veil) + milky * veil) / max(a2, 1e-3);
            a = a2;
        }
        return vec4<f32>(c * aer.a, a);
    }
    // --- the surface's texture and alpha, exactly as the vanilla pass reads them
    let terrain = material.extra.x > 0.5;
    var duv = tex_address(in.uv);
    if (terrain) {
        duv = in.uv * material.extra.z;
    }
    // (without the [texcoordtransX/Y] offset: the transmap, night map and light map stay
    // in place, see fs_main)
    let buv = tex_address(in.uv - in.params.zw);
    let msk_lod = led_lod(buv, vec2<f32>(textureDimensions(t_trans)));
    // Empty paint also needs no tiled diffuse or detail samples. Its brush mask
    // replaces diffuse alpha, so coverage can be checked before those reads.
    if (TERRAIN_PAINT && material.params.x > 1.5 && material.params.z > 0.5
        && material.params.w > 0.5 && enh.debug.x <= 0.5 && material.ambient.w <= 1.5) {
        var coverage = sample_transmap(buv).a;
        if (material.emissive.w < -1.5 && enh.led.y < msk_lod) {
            coverage = textureSampleLevel(t_trans, s_diffuse, buv, enh.led.y).a;
        }
        coverage = smoothstep(0.32, 0.68, coverage);
        if (coverage * material.color.a * in.params.x == 0.0) {
            discard;
        }
    }
    // An LED panel is sampled at the level its screen footprint asks for, held at
    // `enh.led.y` (`Led mip strength`): its dots keep their gaps much further out than the
    // full chain allows, and the shimmer is a fraction of a full-resolution sample's. The
    // levels are worked out here and not inside the branch: derivatives are undefined in
    // non-uniform control flow, and which of the two samples runs is per draw. When the
    // setting does not bite, the plain (anisotropic) sample of the hardware is the better
    // one and stays.
    let pic_lod = led_lod(duv, vec2<f32>(textureDimensions(t_diffuse)));
    let led_pic = material.emissive.w < -1.5 && enh.led.y < pic_lod;
    var tex = diffuse_border(textureSample(t_diffuse, s_diffuse, duv), duv);
    if (led_pic) {
        tex = diffuse_border(textureSampleLevel(t_diffuse, s_diffuse, duv, enh.led.y), duv);
    }
    let diffuse_a = tex.a;
    if (terrain && material.extra.y > 0.0) {
        let det = textureSample(t_light, s_diffuse, in.uv * material.extra.y);
        tex = vec4<f32>(clamp(tex.rgb * det.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), tex.a);
    }
    if (material.params.z > 0.5) {
        // (an LED panel's `\S:n` mask is taken the same way: the dots stay dots when the
        // panel is small, without the full-resolution shimmer)
        var tm = sample_transmap(buv);
        if (material.emissive.w < -1.5 && enh.led.y < msk_lod) {
            tm = textureSampleLevel(t_trans, s_diffuse, buv, enh.led.y);
        }
        tex.a = select(1.0, tm.a, material.params.w > 0.5);
        if (terrain && material.params.x > 1.5) {
            // Coverage belongs to the brush mask, not the angle-dependent diffuse mip.
            tex.a = smoothstep(0.32, 0.68, tex.a);
        }
    }
    let mode = material.params.x;
    // Keep the filtered fractional coverage, but tighten its transition around the cutout
    // edge before MSAA turns it into sample coverage. The MSAA depth prepass skips these
    // draws so uncovered samples keep the depth and colour of the scene behind them.
    if ((ALPHA_TEST || capture) && mode > 0.5 && mode < 1.5) {
        if (ALPHA_TO_COVERAGE) {
            let aa = max(fwidth(tex.a) * 0.5, 1.0 / 255.0);
            // (not `ALPHA_REF - aa`: a layer whose clear glass is alpha 128 kept a third of
            // its samples there, a moire of the layer's paint over every window)
            if (tex.a < ALPHA_REF) {
                discard;
            }
            tex.a = smoothstep(ALPHA_REF - aa, ALPHA_REF + aa, tex.a);
        } else if (tex.a < ALPHA_REF) {
            discard;
        }
    }
    var alpha = tex.a * material.color.a;
    if (mode < 0.5) {
        alpha = 1.0;
    }
    alpha = alpha * in.params.x;
    // Sparse brush masks still cover the whole tile mesh. Empty pixels contribute
    // neither colour nor reflection coverage, so avoid lighting them. Keep fractional
    // edges, debug views, and water (whose Fresnel can raise zero alpha) unchanged.
    if (TERRAIN_PAINT && alpha == 0.0 && enh.debug.x <= 0.5 && material.ambient.w <= 1.5) {
        discard;
    }
    let pre = enh.exposure.x;
    let to_cam = eye - in.world;
    let dist = length(to_cam);
    let v = to_cam / max(dist, 1e-4);
    let h_cam = camera.cam_pos.z - enh.fog.z;
    let h_pt = in.world.z - enh.fog.z;
    // (no fog inside the cab: only the part of the way outside the bus is misty)
    // (the lamps' light in the fog is added over the whole picture afterwards: fog_lamps.wgsl)
    let aer = air(-v, fog_distance(in.world), h_cam, h_pt);
    if (in.params2.w > 1.5) {
        // A vehicle's shadow blob is no surface: it is the sky light the body keeps off the
        // road, a layer that only darkens what lies under it (as OMSI blends it). Shaded as
        // a black surface it took the sky, the wet road's sheen and the lamps on top and
        // hardly darkened anything. The air in front of it stays (the road's own fog, under
        // the blob, is darkened with it as in the original).
        return vec4<f32>(aer.rgb * pre, alpha * aer.a);
    }
    if (material.params.y > 0.5) {
        // unlit (mirror glass, script and text textures): shown at their own brightness,
        // under the tone curve's knee (`display_level`), and `exposure.y` undoes the
        // metering (see ExposureLog in lib.rs)
        let t = tex.rgb * material.color.rgb;
        // A mirror (params.y 0.9) is no display: its picture is the street drawn a moment
        // ago, dark at night. Brightened like a display by the metering (up to 1.6 in the
        // dark) it showed a street far brighter than the one through the windscreen.
        let lift = select(display_dim(enh.exposure.y), min(enh.exposure.y, 1.0), material.params.y < 0.95);
        let c = display_level(t) * lift;
        return vec4<f32>(c * aer.a + aer.rgb * pre, alpha);
    }
    let outside = weather_outside_n(in.world, safe_normal(in.normal), terrain, in.params2.w);
    // the normal as the content gives it: never turned towards the viewer (Direct3D does
    // not either, and OMSI's foliage points every leaf's normal up so the whole crown is lit
    // evenly - turned round, the crown went dark above the horizon line)
    var n = safe_normal(in.normal);
    // the map's water (`MaterialExtra::water`): small waves running over it ripple its
    // normal - fading with the distance, where they would only flicker - so that what it
    // mirrors breaks up as on a lake instead of standing in it as in a pane of glass (#841)
    let is_water = material.ambient.w > 1.5;
    if (is_water) {
        n = normalize(n + vec3<f32>(water_ripple(world_pattern_xy(in.world), camera.post.y) * clamp(1.0 - dist / 250.0, 0.2, 1.0), 0.0));
    }
    // Leaves and fences transmit light. A terrain road-cut mask only removes ground:
    // its remaining pixels must shade like the uncut ground on terrain-mapped splines.
    let thin = !terrain && mode > 0.5 && mode < 1.5;
    let has_env = material.params2.y > 0.0;
    // A blended transmap body is a masked paint surface, not glass. Traffic cars often
    // use this material layout for their body; depth-disabled blends remain glass.
    // Window assets are not consistent about carrying an envmap.  The reliable signal
    // is an explicitly named window, or a depth-disabled blended layer with env/transmap
    // data that identifies a pane rather than a dirt/text overlay. This keeps bus
    // panes on the reflection/transmission path after the material-depth repair.
    // Painted terrain also blends a transmap without writing depth. It is never glass:
    // Fresnel opacity on its empty mask pixels darkens every lower layer at grazing angles.
    let glass = !terrain && mode > 1.5 && (material.bump.z > 0.5 || material.emissive.w > 0.5) &&
        (has_env || material.params.z > 0.5 || material.emissive.w > 0.5);
    // An envmap on opaque vehicle paint is legacy material data, not a request to make
    // the whole body behave like glass. Keep the diffuse/sun response, but use the
    // ordinary rough dielectric path for the body.
    // Foliage and other alpha-tested assets are diffuse silhouettes, not polished surfaces.
    // Letting the generic probe term reflect them creates white sparkles at grazing angles;
    // the photographed envmap is reserved for materials that explicitly request it.
    // (opaque materials reflect as well - chrome handrails, bumpers and wheel trims are
    // opaque with a sphere map, and left out they showed no reflection at all in the
    // enhanced picture, #266 - but through the clear-coat path below: metal only where a
    // mask of its own says so)
    // (not the water: its sphere map is OMSI's stand-in for the sky it mirrors, which the
    // probe holds itself - drawn as paint's photo, it lay on the water as green specks)
    // (a body painted through a [matl_transmap] too - most mod buses' and cars' paint,
    // the W123's: its alpha is the transmap's, the envmap's mask the texture's own, as in
    // the vanilla picture; left out, their paint showed no reflection at all while their
    // windows did)
    let reflective_env = has_env && !thin && !is_water;
    // see-through glass is seen from either side: from inside the bus its normal points
    // away (the vanilla pass takes the angle either way round too); taken as it is, the
    // grazing Fresnel turned the whole windscreen into a milky mirror
    var geo_n = n;
    if (glass && dot(n, v) < 0.0) {
        n = -n;
        geo_n = n;
    }
    // [matl_bumpmap]: the height map's slope bends the normal (tangent frame from the
    // screen-space derivatives of position and texture coordinate): the sun, the lamps and
    // the sky light show its relief, and the reflection moves with it. It is bent only after
    // the specular antialiasing below, which reads the surface's own curvature: read from
    // the bent normal, the height map's noise counted as curvature, the roughness rose past
    // 0.6 and the envmap of a bump-mapped material all but vanished into a dull sheen.
    var bump_d = vec3<f32>(0.0);
    if (reflective_env && material.bump.y > 0.5) {
        let slope = bump_offset(duv);
        let dp1 = dpdx(in.world);
        let dp2 = dpdy(in.world);
        let du1 = dpdx(duv);
        let du2 = dpdy(duv);
        let dp2p = cross(dp2, n);
        let dp1p = cross(n, dp1);
        let t = dp2p * du1.x + dp1p * du2.x;
        let b = dp2p * du1.y + dp1p * du2.y;
        let inv = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-12));
        bump_d = -(t * inv * slope.x + b * inv * slope.y) * 0.6;
    }
    var albedo = tex.rgb * material.color.rgb;
    // OMSI materials have separate diffuse and ambient colours. Some interiors have
    // black diffuse but white ambient: using diffuse for both made them pitch black.
    // Keep the direct response, and weather both colours with the same surface effects.
    // A slot without a texture (ambient.w -1) takes its diffuse colour for both: Omsi.exe's
    // white ambient of every o3d slot under a strong sky turned a coloured model white (#1737).
    var ambient_albedo = select(tex.rgb * material.ambient.rgb, albedo, material.ambient.w < -0.5);
    var detail_factor = 1.0;
    if (camera.flags.x > 0.5 && (terrain || in.params2.w > 0.5)) {
        let k = clamp(1.0 - (dist - 25.0) / 120.0, 0.0, 1.0);
        let pattern_xy = world_pattern_xy(in.world);
        detail_factor = 1.0 + (detail_noise(pattern_xy) - 0.5) * 0.42 * k;
        albedo = albedo * detail_factor;
        ambient_albedo = ambient_albedo * detail_factor;
    }
    // --- the material in physical terms
    // The share of the sphere map the surface shows, as the vanilla picture lays it: with a
    // [matl_envmap_mask] or a [matl_transmap] the mask's alpha (the factor does not count),
    // else the [matl_envmap] factor over the whole surface. `env_where` is where it
    // reflects at all (the mask alone), which decides how smooth it is.
    var refl = 0.0;
    var env_where = 0.0;
    if (reflective_env) {
        let by_mask = material.params.z > 0.5 || has_env_mask() || has_transmap_declared();
        // (without a mask or a transmap the diffuse alpha is no mask: a body whose texture
        // carries an alpha channel for something else reflects all over, as in Vanilla)
        env_where = clamp(reflection_mask(duv, select(1.0, diffuse_a, by_mask)), 0.0, 1.0);
        refl = clamp(select(min(material.params2.y, 1.0), 1.0, by_mask) * env_where, 0.0, 1.0);
    }
    // what of the paint's reflection is left where the share is below what a Fresnel
    // reflectance of zero at normal incidence still averages (1 / 21)
    var coat_share = 1.0;
    var metal = 0.0;
    var f0 = vec3<f32>(0.04);
    var rough = 0.8;
    if (terrain) {
        rough = 0.92;
        f0 = vec3<f32>(0.03);
    } else if (glass) {
        // OMSI's window materials are deliberately very transparent. Raise the base
        // dielectric reflection slightly so the outside scene remains readable through
        // the pane instead of leaving a flat pale surface at normal incidence.
        rough = 0.04;
        // the pane's [matl_envmap] factor says how much it mirrors (its alpha is its
        // transparency, never a mask): from glass's own 4 % up to 12 % for a factor of 1
        // (0.4 on the Scania's panes). Up to 26 % as before, every window of every bus
        // was a mirror - far more than the original's panes reflect (issue #176).
        // ... measured against the vanilla picture: Omsi.exe lays the sphere map over the
        // pane by its factor and the pane shows that as faintly as it shows itself - the
        // share it mirrors is the pane's alpha times the factor (0.25 .. 0.5 on the stock
        // windows), at every angle, with no Fresnel term. Taken as the reflectance
        // averaged over the angles (Schlick's mean, f0 + (1 - f0) / 21, as for the paint),
        // the pane mirrors as much as there and rises towards grazing as glass does; 4 to
        // 12 % at the normal, and three quarters of that, left the windows showing the
        // saloon where the vanilla picture shows the street.
        let share = clamp(alpha * min(material.params2.y, 1.0), 0.0, 1.0);
        f0 = vec3<f32>(clamp((share - 1.0 / 21.0) * 21.0 / 20.0, 0.04, 0.9));
    } else if (reflective_env) {
        // Paint is a clear coat: polished smooth, it mirrors the street as sharply as the
        // windows do, and a Fresnel term makes it rise towards grazing. How much it mirrors
        // is the share above, as the vanilla picture lays the sphere map over the paint by
        // it at every angle: OMSI has no Fresnel term, so the share is taken as the
        // reflectance averaged over the angles the surface is seen at (Schlick's mean,
        // f0 + (1 - f0) / 21). A factor of 1 without a mask is a mirror there, and here; a
        // factor of 0.02 a faint picture, still sharp. Below a mean of 1 / 21 (f0 of zero)
        // the whole reflection is scaled down to the share. (A fixed 4 % coat for every
        // body without a mask made a factor of 1 as faint as one of 0.1, and a roughness
        // taken from the factor blurred the weakest envmaps into nothing.)
        // Any envmap says the surface is polished where its mask says it reflects; where the
        // mask says nothing does - a tyre or a seal on the body's texture - it is the rough
        // rubber or plastic of an unpolished surface.
        // Much more than a few per cent is polished metal, but only where the model says so
        // with a mask of its own ([matl_envmap_mask]).
        let masked = has_env_mask();
        let metal_ok = (u32(material.params2.w + 0.5) & 4u) != 0u;
        metal = select(0.0, smoothstep(0.3, 0.85, refl), masked || metal_ok);
        let coat_rough = mix(0.8, 0.05, smoothstep(0.0, 0.1, env_where));
        let coat = clamp((refl - 1.0 / 21.0) * 21.0 / 20.0, 0.0, 0.95);
        coat_share = mix(clamp(refl * 21.0, 0.0, 1.0), 1.0, metal);
        f0 = mix(vec3<f32>(coat), mix(albedo, vec3<f32>(1.0), 0.4) * refl, metal);
        rough = mix(coat_rough, 0.14, metal);
    } else if (!thin && material.specular.w > 0.0 && dot(material.specular.rgb, vec3<f32>(1.0)) > 0.05) {
        // the o3d material's Blinn-Phong power as GGX roughness
        rough = clamp(sqrt(sqrt(2.0 / (material.specular.w + 2.0))), 0.4, 0.9);
    } else if (thin) {
        rough = 0.7;
    }
    if (is_water) {
        // water: a dielectric of 2 % at normal incidence, nearly a mirror where it is seen
        // flat, smooth but for its waves
        f0 = vec3<f32>(0.02);
        rough = 0.06;
        metal = 0.0;
    }
    // --- a PBR set beside the diffuse texture (`foo_n.png`, `foo_r` / `_m` / `_ao` or
    // `foo_orm`: see omsi_texture::pbr): the normal map bends the normal, the packed map
    // gives the occlusion, roughness and metalness in place of the guesses above
    var pbr_ao = 1.0;
    if (material.pbr.x > 0.5 && !terrain) {
        var tn = textureSample(t_pbr_normal, s_diffuse, duv).xyz * 2.0 - vec3<f32>(1.0);
        // (an OpenGL-style map, green up: `_gl` in its name)
        if (material.pbr.x > 1.5) {
            tn.y = -tn.y;
        }
        n = perturb_normal(n, in.world, duv, tn);
    }
    if (material.pbr.y + material.pbr.z + material.pbr.w > 0.5 && !terrain) {
        let orm = textureSample(t_pbr_orm, s_diffuse, duv).rgb;
        if (material.pbr.y > 0.5) {
            pbr_ao = orm.r;
        }
        if (material.pbr.z > 0.5) {
            rough = clamp(orm.g, 0.03, 1.0);
        }
        if (material.pbr.w > 0.5) {
            metal = orm.b;
            f0 = mix(vec3<f32>(0.04), albedo, metal);
            // (the metalness map's own reflectance, not the envmap's share)
            coat_share = 1.0;
        }
    }
    // rain: roads with [moisture] turn dark and smooth, everything outside a little glossier
    // (not under snow: a snowy road took the rain's gloss and the snow on it shone like
    // plastic in every headlight)
    let dry_snow = 1.0 - clamp(enh.weather.y, 0.0, 1.0);
    let wet_road = camera.shadow.w * material.params2.z * outside * dry_snow;
    let wet_any = camera.shadow.w * outside * select(0.35, 0.0, glass) * dry_snow;
    var puddle = 0.0;
    if (wet_road > 0.0) {
        albedo = albedo * mix(1.0, 0.5, wet_road);
        ambient_albedo = ambient_albedo * mix(1.0, 0.5, wet_road);
        rough = mix(rough, 0.12, wet_road);
        f0 = mix(f0, vec3<f32>(0.02), wet_road);
        // Puddles: standing water pools in low, flat spots rather than spreading evenly
        // over the whole carriageway the way the sheen above does. A world-space mask at a
        // frequency of its own (unrelated to the road's detail noise, so the two do not
        // look tied together) picks out patches that grow with the wetness and vanish again
        // as the road dries; a puddle goes glass-flat and mirrors what is above it. While it
        // is actually raining rather than merely wet, and never while it is snow settling
        // instead (`enh.weather.z` is fed by any precipitation, `.y` singles snow back out),
        // concentric rings cross a puddle where drops land, fading as they widen - the other
        // half of the wheel splashes in `puddles.rs`.
        let pattern_xy = world_pattern_xy(in.world);
        // (the pools: see `road_puddle_coverage`, shared with the classic picture)
        puddle = road_puddle_coverage(in.world, n, wet_road);
        if (puddle > 0.001) {
            // A drop is a few millimetres across and its ring dies away within a hand's
            // breadth, so the shared ripple grid is 12.5 cm wide and a ring grows
            // to RIPPLE_MAX of a cell, about 5 cm: at 2 m cells with rings a metre and a half
            // across, every drop looked like a puddle of its own. Cells run at their own pace
            // and only some of them carry a drop at a time, so the surface reads as many small
            // impacts rather than one pulsing pattern.
            let raining = enh.weather.z * (1.0 - enh.weather.y);
            let ripple = puddle_ripple(pattern_xy, camera.post.y, raining, puddle);
            // Standing water hides most of the fine asphalt grain. Keep dry and damp
            // asphalt's detail, but let the reflected image read across a filled pool.
            albedo = albedo * (1.0 - 0.68 * puddle) / mix(1.0, detail_factor, puddle * 0.8);
            ambient_albedo = ambient_albedo * (1.0 - 0.68 * puddle) / mix(1.0, detail_factor, puddle * 0.8);
            rough = clamp(mix(rough, 0.03, puddle) - ripple.z * 0.12, 0.02, 1.0);
            f0 = mix(f0, vec3<f32>(enh.debug.y), puddle);
            n = normalize(mix(n, geo_n, puddle) + vec3<f32>(ripple.xy, 0.0));
        }
    } else if (wet_any > 0.0) {
        if (!terrain) {
            rough = mix(rough, rough * 0.6, wet_any);
        }
        // Soaked by the rain, a porous surface - soil, a paving stone, plaster, bark -
        // turns darker and deeper in colour: the light that enters the water film and is
        // scattered back by the surface under it is partly reflected down again at the
        // film's top (total internal reflection), and meets the surface once more, which
        // absorbs a share of it each time (Lekner and Dorf, "Why some things are darker
        // when wet", Applied Optics 1988). Painted metal, glass and leaves shed the water.
        let soak = camera.shadow.w * outside * dry_snow * select(0.75, 1.0, terrain)
            * mix(0.45, 1.0, clamp(n.z, 0.0, 1.0)) * select(1.0, 0.0, reflective_env || glass || is_water || thin || metal > 0.5);
        albedo = mix(albedo, wet_albedo(albedo), soak);
        ambient_albedo = mix(ambient_albedo, wet_albedo(ambient_albedo), soak);
    }
    // snow lies on what faces up
    // (not on a shadow blob: whitened, it lit the snow under the bus instead of shading it)
    // (nor on a texture that is the season's snow picture, which shows the map's own snow
    // as OMSI 2 does: see the vanilla shader, #879)
    let snow = enh.weather.y * outside * select(1.0, 0.0, in.params2.w > 1.5 || material.ambient.w > 0.5);
    if (snow > 0.0) {
        let up = clamp(n.z, 0.0, 1.0);
        let ground = select(0.0, 1.0, terrain || material.params2.z > 0.0);
        // (a road kept clear - "snow on road" off - stays asphalt: whitened, it turned the
        // roads white exactly when the weather says they are cleared, #1362)
        let cleared = select(1.0, 0.0, camera.post.z > 0.5 && !terrain && material.params2.z > 0.0);
        let cover = cleared * snow * clamp(max(ground, smoothstep(0.78, 0.95, up) * 0.8), 0.0, 1.0) * (0.55 + 0.35 * tex.a);
        albedo = mix(albedo, vec3<f32>(0.82, 0.84, 0.88), cover);
        ambient_albedo = mix(ambient_albedo, vec3<f32>(0.82, 0.84, 0.88), cover);
        // fresh snow is all but matte: it scatters the light and shows no highlight
        rough = mix(rough, 0.95, cover);
        f0 = mix(f0, vec3<f32>(0.02), cover);
        metal = metal * (1.0 - cover);
    }
    // specular antialiasing: where the normal turns quickly across a pixel (a low-poly
    // bonnet close up, a curved body far away) the surface cannot reflect sharper than that
    // spread, or the interpolated normals show as bands in a mirror-like finish
    if (reflective_env && !glass) {
        let dndx = dpdx(n);
        let dndy = dpdy(n);
        let spread = min((dot(dndx, dndx) + dot(dndy, dndy)) * 2.0, 0.4);
        rough = sqrt(min(rough * rough + spread, 1.0));
    }
    n = safe_normal(n + bump_d);
    var sf: Surface;
    sf.albedo = albedo * (1.0 - metal);
    ambient_albedo = ambient_albedo * (1.0 - metal);
    sf.f0 = f0;
    sf.rough = rough;
    let nv = clamp(dot(n, v), 1e-4, 1.0);
    // --- the sun
    let s = camera.sun_dir.xyz;
    let nl = dot(n, s);
    var direct = vec3<f32>(0.0);
    if (enh.lights.w > 0.0 && max(enh.sun_open.r, enh.sun_open.g) > 1e-5) {
        var shadow = 0.0;
        if (glass && nl > 0.0) {
            // a pane lets nearly all of it through: the sun on it is its glint, for which one
            // compare says enough (the soft filter over a cab's windscreen, doors and side
            // windows was a millisecond of the frame)
            shadow = sun_shadow_hard(in.world, n);
        } else if (nl > 0.0 || thin) {
            shadow = sun_shadow_soft(in.world, n, thin);
        }
        // (the clouds' shade is read only where the sun is used at all: not on a back face)
        if (shadow > 0.0) {
            shadow = shadow * cloud_shade_at(in.world);
        }
        let e_sun = enh.sun_open.rgb * shadow;
        if (thin) {
            // foliage: a crown of leaves facing every way, whose normals OMSI points up
            // only to light it evenly - lit by the sun from any side (the shadow map
            // darkens its far side), a little through the leaves as well. A crown is
            // hundreds of leaves at every angle: on average about half of the sun falls on
            // them square on, whatever the sun's height (with the up-pointing normals alone a
            // low sun left every tree dull and dark while the walls beside it glowed). Seen
            // against the sun a leaf glows with what comes through it - yellow-green, the
            // light having passed the leaf's colour twice.
            let through = pow(clamp(dot(-v, s), 0.0, 1.0), 3.0);
            let leaf = sf.albedo / PI;
            direct = e_sun * (leaf * (0.42 + 0.3 * max(nl, 0.0) + 0.08 * max(-nl, 0.0))
                + leaf * min(sf.albedo * 2.2, vec3<f32>(1.0)) * through * 0.45);
        } else if (nl > 0.0) {
            // the sun is a disc, not a point: no highlight sharper than it
            let a = max(rough * rough, 0.012);
            let h = normalize(s + v);
            let spec = d_ggx(max(dot(n, h), 0.0), a) * v_smith(nv, nl, a) * f_schlick(f0, dot(v, h));
            direct = e_sun * nl * (sf.albedo / PI * (vec3<f32>(1.0) - f_schlick(f0, nl)) + spec);
        }
    }
    // --- the moon: by night a directional light as the sun is, with its shadow when the
    // maps are drawn along it
    let em = enh.moon_light.rgb;
    if (max(em.r, em.g) > 1e-9) {
        let m = enh.moon.xyz;
        let nlm = dot(n, m);
        if (nlm > 0.0 || thin) {
            var ms = 1.0;
            if (enh.moon_light.w > 0.5) {
                ms = sun_shadow_soft(in.world, n, thin);
            }
            // (the clouds' shade, when the map is drawn for the moon)
            ms = ms * cloud_moon_shade_at(in.world);
            let leaf = sf.albedo / PI;
            if (thin) {
                direct = direct + em * ms * leaf * (0.42 + 0.3 * max(nlm, 0.0));
            } else {
                direct = direct + em * ms * nlm * leaf;
            }
        }
    }
    // --- a lightning flash: a bluish-white light from where it is, for a few hundredths of a
    // second, without a shadow (it is brief, and far off and spread by its cloud); inside the
    // player's vehicle what comes in through the windows
    let ef = enh.flash.w;
    if (ef > 0.0) {
        let nlf = dot(n, enh.flash.xyz);
        let e = vec3<f32>(0.9, 0.93, 1.0) * ef * mix(0.3, 1.0, outside);
        if (thin) {
            direct = direct + e * sf.albedo / PI * (0.42 + 0.3 * max(nlf, 0.0));
        } else {
            direct = direct + e * max(nlf, 0.0) * sf.albedo / PI;
        }
    }
    // --- sky and ground
    var ao = 1.0;
    if (camera.clouds.w > 0.5 && !capture) {
        ao = ao_at(in.clip.xy, in.world);
    }
    // AO is generated from the opaque depth buffer.  A transparent bus pane therefore
    // samples the seats/dashboard behind it and makes their dark outlines crawl across the
    // glass as the camera moves.  The pane has its own transmission/reflection path; it must
    // not inherit occlusion belonging to geometry on the far side of the window.
    // (nor any other blended surface: a van's translucent door showed the shade of what
    // stood behind it)
    // (a decal - a text texture, a sticker - lying on an opaque surface takes that
    // surface's, see `ao_on_decal`)
    if (glass) {
        ao = 1.0;
    } else if (mode > 1.5) {
        ao = select(1.0, ao_on_decal(in.clip.xy, in.world), camera.clouds.w > 0.5 && !capture);
    }
    ao = ao * pbr_ao;
    let fr = f_schlick(f0, nv);
    // The sky and the ground light what they reach: inside a vehicle (and the people riding
    // in it) only what its glass and openings let in, and what its inside throws back (the
    // vehicle's baked sky volume); everywhere else the open sky's.
    let vsky = vehicle_sky_at(in.world, n, in.entry);
    let e_amb = vsky.e * ao_bounce(ao, ambient_albedo) + vsky.bounce;
    var ambient = e_amb * ambient_albedo / PI * (vec3<f32>(1.0) - fr * (1.0 - rough));
    // --- reflections: the sky probe, as sharp as the surface is smooth
    var r = reflect(-v, n);
    // a reflection pointing into the surface would show the probe's ground: bend it up
    let below = dot(r, geo_n);
    if (below < 0.0) {
        r = normalize(r - geo_n * below * 1.02);
    }
    // A wet road, a wet pavement is no mirror: a soft, dim sheen of what stands round it, a
    // puddle a blurred picture of it (panes, envmapped paint and still water keep their own
    // smoothness). Its reflection is taken this rough, at this share.
    let wet_only = !(reflective_env || glass || is_water || ((material.pbr.z > 0.5 || material.pbr.w > 0.5) && !terrain));
    let refl_rough = select(rough, max(rough, mix(0.35, 0.16, puddle)), wet_only);
    let wet_share = select(1.0, mix(0.35, 0.6, puddle), wet_only);
    let lod = refl_rough * (enh.lights.x - 1.0);
    // (An envmapped surface the cab classification counts as cab - a face up under a
    // vehicle's roof - reflects the same as anywhere else, as the vanilla picture lays its
    // sphere map by the material alone. Its reflection used to be swapped for the cab's
    // grey light and its photo switched off: the shoulder rounding into a bus's roof and the
    // cap over its destination display faded into a flat grey wherever they faced the sky,
    // unlike the same models in OMSI.)
    var env = vec3<f32>(0.0);
    if (reflective_env) {
        // A [matl_envmap] material mirrors its photographed environment, as the vanilla
        // picture lays it: the photo's own brightness is how bright the reflection is. A
        // value of 1 in it is the screen's white, a white surface in the day's light, so
        // here the photo is lit by that light - the sun on a level surface and the sky's
        // and the moon's - and grows dark with the dusk, an overcast sky and the night.
        // (Taken as a mere tint of the sky probe, its brightness was thrown away: a model's
        // dark photo - a black window band's `envmap_escuro` at 0.4, a quarter as bright as
        // the usual ones - mirrored the bright sky like any other, the black band nearly as
        // light as the white paint beside it, where the vanilla picture and a real bus show
        // it dark.)
        // Looked up by the reflection's direction in the world, not in the camera's frame
        // as Direct3D's sphere map does: taken from the camera, what a standing bus
        // mirrored changed whenever the view turned - one picture from one angle,
        // another from the next, trees sliding in from nowhere. Height gives the photo's
        // rows (sky, the horizon's trees and houses, the ground), the compass direction
        // a gentle drift across it that stays put in the world.
        let az = atan2(r.y, r.x);
        var env_uv = vec2<f32>(0.5 + 0.3 * sin(az), 0.5 + 0.45 * clamp(r.z, -1.0, 1.0));
        if (material.bump.y > 0.5) {
            env_uv = env_uv + bump_offset(duv);
        }
        // (with the mip level its footprint needs on top of the blur: a fixed level showed
        // the photo's trees as contour lines across a car's curved bonnet close up, and
        // paint takes it as blurred as the vanilla path does)
        let photo = textureSampleBias(t_env, s_diffuse, env_uv, max(rough * 16.0, select(2.0, 0.0, glass))).rgb;
        let photo_avg = textureSampleLevel(t_env, s_diffuse, vec2<f32>(0.5, 0.5), 12.0).rgb;
        // (at every height the reflection points to, as the vanilla picture lays its sphere
        // map over the whole surface: kept to a band round the horizon, a tilted pane seen
        // from above - a destination display's glass - showed the photo inside an ellipse,
        // the cone where the reflection is near level, and plain probe sky round it)
        // Only a smooth surface mirrors the photo's picture; a satin one a quarter of its
        // contrast, round its mean. (A car's bonnet is a handful of triangles: the photo's
        // mip level by its footprint above keeps its trees from turning into contour lines
        // across it close up.)
        let sharpness = 1.0 - smoothstep(0.05, 0.25, rough);
        // ... and not in a fog: there is nothing sharp out there to mirror. The photo's
        // trees stood as flat grey silhouettes on every pane in fog, in front of the real
        // (fogged) trees behind the glass - outlines of trees that are not there
        let clear_air = exp(-enh.fog.x * 150.0);
        let shown = mix(photo_avg, photo, mix(0.25, 1.0, sharpness) * clear_air * enh.debug.z);
        // Inside a vehicle the light on what it mirrors is what gets in there: the sky and
        // the moon through its glass and openings (the sky volume's share, as the probe's
        // reflection below), the sun only where it reaches the surface itself. (Lit by the
        // sun whatever shaded it, the instruments' glass under a dashboard's hood lay as a
        // milky veil over the dark gauges on a sunny day, several times brighter than the
        // sky's share alone; under an overcast sky the two are the same light.)
        var sun_here = 1.0;
        if (vsky.inside > 0.0 && enh.lights.w > 0.0) {
            sun_here = mix(1.0, sun_shadow_hard(in.world, n) * glass_sun(in.world), vsky.inside);
        }
        let sky_in = mix(1.0, vsky.open, vsky.inside);
        let day_white = ((sh_irradiance(vec3<f32>(0.0, 0.0, 1.0))
            + enh.moon_light.rgb * max(enh.moon.z, 0.0)) * sky_in
            + enh.sun.rgb * max(camera.sun_dir.z, 0.0) * sun_here) / PI;
        env = shown * day_white;
    } else {
        env = textureSampleLevel(t_probe, s_lin, to_cube(r), lod).rgb * enh.fog_color.w;
        // in a street the low sky is hidden behind houses and trees, which reflect about as
        // much light as a quarter-white wall (without this every surface wore a milky sheen
        // of the bright horizon, strongest against a low sun); below the horizon the probe
        // holds the ground itself
        let surround = enh.fog_color.rgb * (0.25 / 0.9);
        let open = smoothstep(-0.05, 0.35, r.z);
        env = mix(surround, env, mix(open, 1.0, 0.25));
        // Inside a vehicle the probe's sky shows only through its glass and openings. (An
        // envmap's photo above - the model's own picture, kept as the vanilla picture lays
        // it - is lit by the light in there instead, not by the open day's.)
        env = env * mix(1.0, vsky.open, vsky.inside);
    }
    // what the SSAO darkens, it also keeps reflections out of
    let spec_occ = clamp(pow(nv + ao, exp2(-16.0 * rough - 1.0)) - 1.0 + ao, 0.0, 1.0);
    // (a PBR set's roughness or metalness map says how it reflects: the probe, as for an envmap)
    let pbr_reflects = (material.pbr.z > 0.5 || material.pbr.w > 0.5) && !terrain;
    // (a wet road mirrors the sky probe as well; and what reflects nothing keeps the light
    // the Fresnel term took off its ambient above - at a grazing angle that term is near 1,
    // and the far road and ground went dark with no reflection in its place, #374)
    let reflects = reflective_env || glass || pbr_reflects || is_water || wet_road > 0.0;
    var refl_f = env_brdf(f0, rough, nv) * spec_occ * select(1.0, wet_road, !(reflective_env || glass || pbr_reflects || is_water)) * wet_share * coat_share;
    if (!reflects) {
        ambient = e_amb * ambient_albedo / PI;
    }
    var reflection = select(vec3<f32>(0.0), env * refl_f, reflects);
    // --- the lamps, the cabin light and what glows by itself
    // ([nomaplighting] objects are not lit by the map's lamps; light-mapped roads are, with
    // the tile light map on top)
    // (no shadows inside the player's own vehicle, whose cab the depth hardly shows, nor in
    // the probe's capture)
    let lamps = lamp_light(in.world, n, v, sf, thin, !capture) * select(1.0, 0.0, material.params.y > 0.2 && material.params.y < 0.3);
    // [interiorlight]: OMSI adds its lamps' light to the lit meshes whatever the daylight,
    // so a switched-on saloon is brighter by day as well and only stands out more at night.
    // Taken as a lamp against the daylight exposure it vanished by day altogether.
    // (in the picture's own terms, as the vanilla pass adds it: scaled with the metering it
    // grew with the night and whitened the saloon)
    // (the lamps' light does not reach into the gaps under the seats and round the
    // handrails either: without the ambient occlusion on it they glowed through there)
    let cabin_light = interior_lamps(in.world, n, in.params2.z);
    let cabin = sf.albedo * cabin_light * mix(1.0, ao, 0.85);
    var rgb = (direct + ambient + lamps) * pre + cabin;
    // A material's own emissive colour ([matl_allcolor], an .x's emissive) is the texture at
    // full brightness in Omsi.exe: shown at the screen's white, not scaled with the eye's
    // night adaptation - a texture lit that way by [matl_allcolor] glared at several times
    // white at night (#1228, #1236). (The night maps of lit windows keep their light.)
    var emit = tex.rgb * material.emissive.rgb * clamp(enh.exposure.z * 2.0, 0.8, 1.0);
    // (the tile light map on the splines and [LightMapMapping] objects is the vanilla
    // path's: here the map's lamps light them, tinted from that map, as they light every
    // other surface - added on top it lit the roads twice, with a hard edge where a road
    // met a square that is an object)
    if (material.extra.w > 0.5) {
        let nuv = select(buv, vec2<f32>(in.uv.x, 1.0 - in.uv.y), terrain);
        let switched = material.extra.w > 1.5;
        let night = select(camera.sun_color.w, 1.0, switched);
        // (a switched one is the display's own state: not dimmed with the instance's night
        // lighting, which is 0 by day and left the Procity's pressure screen black)
        let nm = sample_nightmap(nuv).rgb * night * select(clamp(in.params2.y, 0.0, 1.0), 1.0, switched);
        if (terrain) {
            // the tile's light map: the lamps' light on the ground
            rgb = rgb + sf.albedo / PI * nm * enh.lights.y * 3.0 * pre;
        } else {
            // lit windows and signs; a switched lamp or display holds up against daylight
            // as the self-illuminated materials do
            // (a window lit from inside shows some 80 cd/m² - a room's 300 lux off its
            // walls and through a curtain - an illuminated sign more: over the dark street
            // round it, well over the screen's white, and the eye's glare blooms round it)
            emit = emit + nm * select(enh.exposure.z * 3.6, max(enh.exposure.z * 2.0, 0.8), switched);
        }
    }
    if (material.params2.x > 0.5 && !terrain) {
        // [matl_lightmap]: laid onto the light with ADDSMOOTH in Omsi.exe (see the vanilla
        // shader), so it adds what the surface's own light leaves: little by day, fully at
        // night, and less where the saloon lamps light the surface already. (As an emission
        // at 0.6 of the texture by day and on top of the lamps at night, a switched-on
        // cabin's light-mapped parts were flat white.)
        let lm = textureSample(t_light, s_diffuse, buv).rgb;
        let night = clamp(camera.sun_color.w, 0.0, 1.0);
        let left = (vec3<f32>(1.0) - clamp(cabin_light, vec3<f32>(0.0), vec3<f32>(1.0))) * (0.12 + 0.88 * night);
        let w = lm * left * clamp(in.params2.x, 0.0, 1.0);
        if (material.emissive.w < -1.5) {
            emit = emit + tex.rgb * w * max(enh.exposure.z * 2.0, 0.6);
        } else {
            // ... and as there it lifts the surface to its texture's own colour at the
            // most, shown as a display is (see the unlit path): taken as a light of the
            // night's level on top, a white light map (`weiss.bmp`, laid on a display so
            // it shows at night) went past the tone curve's knee and bleached its colours -
            // the Procity's red and blue gauges pink and lavender (#827). (An LED panel's
            // light map stays as it was: its dots are meant to burn above their colour.)
            // (not dimmed with the night as a screen's own glow is, `display_dim`: what the
            // light map lights is switched on, and at night it is the brightest thing in
            // the cab - dimmed to 15 %, a lit destination sign or a lit dashboard text
            // stood far darker than in the vanilla picture; only the metering's lift is
            // held at its own colour in the dark)
            let lit_level = mix(enh.exposure.y, min(enh.exposure.y, 1.0), night);
            emit = emit + max(display_level(tex.rgb) * lit_level - rgb, vec3<f32>(0.0)) * w;
        }
    }
    if (material.emissive.w < -1.5) {
        // an LED panel (see MaterialExtra::led): the lit dots - the alpha the `\S:n` script
        // texture carries, in the colour of the panel's own texture - are the panel's own
        // light, drawn as bright as the settings ask for (`Led glow`, 16 levels, 0 = off).
        // The glow takes them where it leaves every other screen out of its source
        // (`post.wgsl`) and blooms a halo around the panel. (Kept at their own brightness
        // however the metering treats the scene, as a display's text is.) Its light is its
        // white light map's, so it goes out with that map's variable (the busbar, the
        // lights) as the Omsi.exe stage does.
        let lm_gate = select(1.0, clamp(in.params2.x, 0.0, 1.0), material.params2.x > 0.5);
        // (in the cab - a dashboard's LCD lit by a white map reads as a panel - it dims at night)
        emit = emit + tex.rgb * enh.led.x * alpha * lm_gate * max(enh.exposure.z * 2.0, 0.8) * mix(1.0, display_dim(1.0), 1.0 - outside);
    } else if (material.emissive.w < -0.5) {
        // a display's text (see MaterialExtra::display)
        emit = emit + tex.rgb * 0.35 * max(enh.exposure.z * 2.0, 0.8) * display_dim(1.0);
    }
    rgb = rgb + emit;
    if (enh.debug.x > 0.5) {
        // OMSI_DEBUG_ENHANCED: one term alone, as it lands on the screen
        let dm = i32(enh.debug.x);
        var dc = vec3<f32>(0.0);
        switch dm {
            case 1: { dc = vec3<f32>(sun_shadow_soft(in.world, n, thin)); }
            case 2: { dc = vec3<f32>(ao); }
            case 3: { dc = n * 0.5 + vec3<f32>(0.5); }
            case 4: { dc = vec3<f32>(aer.a); }
            case 5: { dc = e_amb * pre * 0.1; }
            case 6: { dc = reflection * pre; }
            case 7: { dc = sf.albedo; }
            case 8: { dc = direct * pre; }
            case 9: { dc = aer.rgb * pre; }
            case 11: { dc = vec3<f32>(fract(dist / 10.0), dist / 1000.0, in.clip.z * 100.0); }
            case 12: { dc = vec3<f32>(mode * 0.5, f32(terrain), in.params2.w); }
            case 13: { dc = vec3<f32>(vsky.inside, ao, vsky.open); }
            case 14: { dc = (ambient + direct) * pre; }
            case 15: { dc = lamps * pre; }
            case 16: { dc = emit; }
            // (f0 as it is: a factor of 1 without a mask takes it near 1, and ten times that
            // overflowed into the other channels in the tone mapping)
            case 17: { dc = vec3<f32>(rough, f0.g, metal); }
            default: { dc = vec3<f32>(alpha, f32(glass), f32(has_env)); }
        }
        return vec4<f32>(dc, 1.0);
    }
    if (glass) {
        // see-through glass: the reflection is added on top of what shows through, so
        // the blend keeps it where the glass itself is faint - but not where the texture
        // is not there at all: Omsi.exe leaves the alpha as the texture has it, so a
        // see-through part of a blended layer (the clear ground of a sticker on the
        // cab's wall, #861) shows no reflection; made up to a quarter opaque by it, the
        // whole rectangle of the sticker mirrored the sky
        let cover = smoothstep(0.0, 0.05, alpha);
        let refl_rgb = reflection * pre * cover;
        let rl = dot(refl_rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        // (a pane passes most light: a reflection making it up to 60 % opaque laid a grey
        // veil over the destination display behind the windscreen and the saloon)
        let a2 = clamp(alpha + (1.0 - alpha) * clamp(rl * 0.25 + fr.g, 0.0, 0.25) * cover, alpha, 1.0);
        let c = (rgb * alpha + refl_rgb) / max(a2, 1e-3);
        // (the condensation on the pane is its rain film's: see `pane_condensation`)
        return vec4<f32>(c * aer.a + aer.rgb * pre, a2);
    }
    rgb = rgb + reflection * pre;
    // The later screen-space pass replaces only this fraction of the sky reflection.
    // A miss adds zero, so the existing sky, Fresnel and fog stay the fallback. Colour
    // and coverage are resolved together, including terrain painting and glass over roads.
    if (!glass && !reflective_env) {
        let weight = clamp(puddle * env_brdf(f0, rough, nv).g
            * select(wet_road, 1.0, pbr_reflects) * wet_share * aer.a, 0.0, 1.0);
        *puddle_weight = vec2<f32>(weight, weight * spec_occ);
    }
    // water hides what lies under it as far as it reflects (Fresnel): see-through from
    // above, a mirror of the sky towards the horizon
    let a_out = select(alpha, clamp(alpha + (1.0 - alpha) * fr.g, alpha, 1.0), is_water);
    return vec4<f32>(rgb * aer.a + aer.rgb * pre, a_out);
}

// Small waves on the water at map point `p` (m) and time `t` (s): the slope of four wave
// trains of 1.3 to 4.7 m running different ways.
fn water_ripple(p: vec2<f32>, t: f32) -> vec2<f32> {
    var g = vec2<f32>(0.0);
    let dirs = array<vec2<f32>, 4>(vec2<f32>(0.8, 0.6), vec2<f32>(-0.45, 0.89), vec2<f32>(0.96, -0.28), vec2<f32>(-0.7, -0.71));
    let lens = array<f32, 4>(4.7, 2.9, 1.9, 1.3);
    for (var i = 0; i < 4; i = i + 1) {
        let k = 6.2831853 / lens[i];
        // deep-water waves: their speed goes with the square root of their length
        let w = sqrt(9.81 * k);
        g = g + dirs[i] * cos(dot(p, dirs[i]) * k - w * t) * 0.045;
    }
    return g;
}

// Shade the complete local vehicle from the reflected eye. Main-camera ambient
// occlusion is not applicable to this view beneath the road.
@fragment
fn fs_puddle_vehicle(input: FsIn) -> @location(0) vec4<f32> {
    // One reflected camera for the complete vehicle, including its transparent panes.
    let plane = vehicle_reflection.plane;
    let height = dot(plane.xyz, input.world) - plane.w;
    if (height < 0.0 || material.emissive.w > 1.5) { discard; }
    var unused = vec2<f32>(0.0);
    let eye = camera.cam_pos.xyz - 2.0 * plane.xyz * (dot(plane.xyz, camera.cam_pos.xyz) - plane.w);
    return shade_enhanced(input, &unused, true, eye);
}

@fragment
fn fs_puddle_chassis() -> @location(0) vec4<f32> {
    return vec4<f32>(sh_irradiance(vec3<f32>(0.0, 0.0, -1.0)) * enh.exposure.x * 0.025, 1.0);
}

// The sky occlusion map (spec 009 US3, `passes/sky_map.rs`): the scenery seen straight down,
// the highest surface of each column in the left half and the lowest one facing down in the
// right half (depth turned round: the nearest from below is kept). `out.normal` is the
// world normal, for the undersides of one-sided meshes.
fn sky_map_vertex(in: VsIn) -> VsOut {
    let e = draw_list[in.inst];
    let m = model_matrix(e);
    let wp = m * vec4<f32>(in.pos, 1.0) + vec4<f32>(tree_sway(in.pos, m), 0.0);
    var out: VsOut;
    out.clip = camera.sky_map_view_proj * wp;
    out.world = wp.xyz;
    out.normal = (m * vec4<f32>(in.normal, 0.0)).xyz;
    out.spec_sun = vec3<f32>(0.0);
    out.spec_sky = vec3<f32>(0.0);
    let pr = inst_params[e * 2u];
    out.uv = in.uv + pr.zw;
    out.params = pr;
    out.params2 = inst_params[e * 2u + 1u];
    if (pr.y < 0.5) {
        out.clip = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    return out;
}

@vertex
fn vs_sky_map_top(in: VsIn) -> VsOut {
    return sky_map_vertex(in);
}

@vertex
fn vs_sky_map_under(in: VsIn) -> VsOut {
    var out = sky_map_vertex(in);
    out.clip.z = out.clip.w - out.clip.z;
    return out;
}

// A one-sided mesh's faces turned up are no underside (the ground under a roof, a roof's
// top): only its faces turned down are kept.
@fragment
fn fs_sky_map_under(in: FsIn) {
    if (in.normal.z > 0.0) {
        discard;
    }
}

@fragment
fn fs_sky_map_under_test(in: FsIn) {
    let hole = shadow_cut_out(in);
    if (hole || in.normal.z > 0.0) {
        discard;
    }
}
