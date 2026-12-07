// The sky as the sky cube holds it (drawn a face a frame by `fs_sky_cube`, divided by the
// table scale): rgb, and how much cloud covers the direction.
@group(0) @binding(17) var t_sky_cube: texture_cube<f32>;

// How far under the layer's base (m) the clouds are marched for each pixel instead of read
// from the sky cube.
const CLOUD_LIVE_MARGIN: f32 = 150.0;

@fragment
fn fs_enhanced(in: VsOut) -> @location(0) vec4<f32> {
    return enhanced_sky(in);
}

fn enhanced_sky(in: VsOut) -> vec4<f32> {
    let d = normalize(in.dir);
    let pre = enh.exposure.x;
    // The clouds of the cube are seen from its eye with the parallax taken out, which holds
    // while they are far: with the camera inside the layer or within a few tens of metres
    // of its base (a low ceiling, a hill top) the clouds are close, the correction fails
    // and the picture smears from the zenith as the camera moves. There the clouds are
    // marched for the pixel, the way the cube is drawn, with a fixed noise for the start.
    // (A storm's cells stand on the same base: under one, or inside it, they are marched
    // for the pixel as well.)
    let pix = max(length(dpdx(d)), length(dpdy(d)));
    var col: vec3<f32>;
    var cloud_cover: f32;
    let clouds = camera.clouds.x > 0.001 || enh.storm_info.x >= 1.0;
    if (clouds && camera.cam_pos.z > cloud_bottom() - CLOUD_LIVE_MARGIN) {
        cloud_jitter = fract(52.9829189 * fract(dot(in.clip.xy, vec2<f32>(0.06711056, 0.00583715))));
        let c = cloud_layer(d, sky_table(d), pix);
        let h0 = camera.cam_pos.z - enh.fog.z;
        let a = air_of(d, 30000.0, h0, h0 + 30000.0 * max(d.z, 0.0), 0.0);
        col = c.rgb * a.a + a.rgb;
        cloud_cover = c.a;
    } else {
        // the cube is drawn from its own eye (lib.rs Probe::cube_eye): look the clouds' base up
        // from there, so the sky does not slide with a camera that moved since
        var ld = d;
        let tb = cloud_shell(d, cloud_bottom());
        if (tb > 0.0 && camera.cam_pos.z < cloud_bottom()) {
            ld = normalize(d * min(tb, CLOUD_MAX_DIST) - enh.eye.xyz);
        }
        let cube = textureSampleLevel(t_sky_cube, s_lin, vec3<f32>(ld.x, ld.z, ld.y), 0.0);
        col = cube.rgb * enh.ground.w;
        cloud_cover = cube.a;
    }
    var sun_px = vec3<f32>(0.0);
    // the sun: a limb-darkened disc as bright as its irradiance spread over its size,
    // behind whatever cloud there is
    let sd = normalize(camera.sun_dir.xyz);
    let r = enh.sun.w;
    let cosang = dot(d, sd);
    if (cosang > cos(r * 1.5) && d.z > -0.02) {
        let x = clamp(acos(clamp(cosang, -1.0, 1.0)) / r, 0.0, 1.5);
        let disc = 1.0 - smoothstep(0.85, 1.1, x);
        let limb = 1.0 - 0.6 * (1.0 - sqrt(max(1.0 - min(x, 1.0) * min(x, 1.0), 0.0)));
        let cover = cloud_cover;
        let h0 = camera.cam_pos.z - enh.fog.z;
        let t = air_of(d, 30000.0, h0, h0 + 30000.0 * max(d.z, 0.0), 0.0).a;
        let l = enh.sun_disc.rgb / (PI * r * r) * disc * limb * (1.0 - cover) * enh.lights.w * t;
        sun_px = l;
    }
    col = col + night_sky(d, cloud_cover, dpdx(d), dpdy(d));
    if (enh.flash_point.w > 0.5) {
        col = col + flash_sky(d, cloud_cover, pix);
    }
    // the dome is drawn pre-exposed; the disc only a little over white: the eye's glare round
    // it is drawn from its light (fog_lamps.wgsl `sun_glare`), and from the disc's pixels
    // as well the glow would have counted it twice
    return vec4<f32>(min(col * pre, vec3<f32>(4000.0)) + min(sun_px * pre, vec3<f32>(24.0)), 1.0);
}

// How wide (m) the patch of cloud a flash lights looks, and the bolt's own halo against
// its core.
const FLASH_GLOW_SIZE: f32 = 1500.0;
const BOLT_HALO: f32 = 0.3;

// A lightning flash towards d (radiance, scene units): the cloud glowing round it, as much
// light in all as it throws on the camera (`enh.flash.w`); for a bolt to the ground also the
// patch of the cloud's base it leaves lit, and the bolt itself, a line a pixel or more wide
// along its points (`enh.bolt`) holding that light again, its branches dimmer; all behind the
// air between, which in a heavy shower leaves a far bolt faint.
fn flash_sky(d: vec3<f32>, cover: f32, pix: f32) -> vec3<f32> {
    let e = enh.flash.w;
    let p = enh.flash_point.xyz;
    let dist = max(length(p), 1.0);
    let h0 = camera.cam_pos.z - enh.fog.z;
    let through = air_of(normalize(p), dist, h0, h0 + p.z, 0.0).a;
    let white = vec3<f32>(0.9, 0.93, 1.0) * e * through;
    // the glow: a Gaussian patch round the flash, as wide as a cell's heart seen from here,
    // brighter where the sky shows cloud
    let sigma = clamp(atan(FLASH_GLOW_SIZE / dist), 0.01, 1.2);
    var glow_at = p;
    var glow = 1.0;
    if (enh.flash_point.w > 1.5) {
        // (a bolt lights the cloud's base above where it struck: its first point)
        glow_at = enh.bolt[0].xyz;
        glow = 0.5;
    }
    let th = acos(clamp(dot(d, normalize(glow_at)), -1.0, 1.0));
    var col = white * glow * (0.3 + 0.7 * cover) * exp(-th * th / (sigma * sigma))
        / (PI * sigma * sigma);
    if (enh.flash_point.w < 1.5) {
        return col;
    }
    // (as many points as the bolt has: a bound the shader compiler cannot unroll, #324)
    let n = min(i32(enh.storm_info.z), 24);
    // the bolt: how long it looks in all (its segments' angles, by how bright each is)
    var total = 0.0;
    for (var i = 1; i < n; i++) {
        let w = enh.bolt[i].w;
        if (w < 0.0) {
            break;
        }
        let a = enh.bolt[i - 1].xyz;
        let b = enh.bolt[i].xyz;
        total = total + w * length(b - a) / max(length(0.5 * (a + b)), 1.0);
    }
    if (total <= 0.0) {
        return col;
    }
    // each segment a line across which its light is spread as a Gaussian of width delta
    var line = 0.0;
    for (var i = 1; i < n; i++) {
        let w = enh.bolt[i].w;
        if (w < 0.0) {
            break;
        }
        if (w <= 0.0) {
            continue;
        }
        let a = enh.bolt[i - 1].xyz;
        let b = enh.bolt[i].xyz;
        let ab = b - a;
        let a_off = a - d * dot(d, a);
        let ab_off = ab - d * dot(d, ab);
        let t = clamp(-dot(a_off, ab_off) / max(dot(ab_off, ab_off), 1e-6), 0.0, 1.0);
        let q = a + ab * t;
        let along = dot(d, q);
        if (along <= 0.0) {
            continue;
        }
        let off = length(a_off + ab_off * t) / along;
        // (never thinner than a pixel and a bit; a near bolt a few metres wide)
        let delta = max(1.2 * pix, 2.0 / along);
        let core = exp(-(off * off) / (delta * delta)) / (delta * 1.7725);
        let halo_w = 25.0 * delta;
        let halo = exp(-(off * off) / (halo_w * halo_w)) / (halo_w * 1.7725);
        line = line + w * ((1.0 - BOLT_HALO) * core + BOLT_HALO * halo);
    }
    return col + white * line / total;
}

// The mirrors of an Enhanced picture are drawn with the plain shading (lib.rs, the cost of
// the enhanced shader in a small picture), but their sky is this one, tone-mapped here
// with the window's curve (post.wgsl `natural_tone`): the plain envir.cfg sky showed a blue
// dusk in the mirrors over the window's grey one, or the other way round (#1754, #1449).
// The meter's correction is left out (by day a few tenths of a stop at most).
fn mirror_tone(color: vec3<f32>, contrast: f32) -> vec3<f32> {
    let knee = 0.66;
    let x = max(color, vec3<f32>(0.0));
    let y = 0.18 * pow(x / 0.18 + vec3<f32>(1e-7), vec3<f32>(contrast));
    let peak = max(y.r, max(y.g, y.b));
    if (peak <= knee) {
        return y;
    }
    let d = 1.0 - knee;
    let shoulder = vec3<f32>(knee) + d * (vec3<f32>(1.0) - exp(-(y - vec3<f32>(knee)) / d));
    let soft = select(y, shoulder, y > vec3<f32>(knee));
    let np = knee + d * (1.0 - exp(-(peak - knee) / d));
    let o = mix(y * (np / peak), soft, 0.4);
    let g = 1.0 - 1.0 / (0.3 * (peak - np) + 1.0);
    return mix(o, vec3<f32>(np), g);
}

@fragment
fn fs_enhanced_mirror(in: VsOut) -> @location(0) vec4<f32> {
    let hdr = enhanced_sky(in).rgb;
    return vec4<f32>(clamp(mirror_tone(hdr, max(enh.debug.w, 1.0)), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

// The moon and the stars towards d (radiance), behind what cloud covers it. The moon is a
// lit sphere: its lit side faces the sun, its phase is what the sun's direction makes of
// it, and its grey seas darken parts of the disc. The stars are the star map's (stars.wgsl),
// turning with the sky, each a point about a pixel across in its class's colour; they show
// only where the sky behind them is dark - a lit city's glow and the haze leave the
// brightest few. dx and dy: how d changes a pixel across and a pixel down.
fn night_sky(d: vec3<f32>, cover: f32, dx: vec3<f32>, dy: vec3<f32>) -> vec3<f32> {
    var col = vec3<f32>(0.0);
    if (d.z < -0.01) {
        return col;
    }
    let h0 = camera.cam_pos.z - enh.fog.z;
    let through = air_of(d, 30000.0, h0, h0 + 30000.0 * max(d.z, 0.0), 0.0).a * (1.0 - cover);
    if (through < 0.01) {
        return col;
    }
    let m = enh.moon.xyz;
    let r = enh.moon.w;
    let cm = dot(d, m);
    if (cm > cos(r * 1.3) && max(enh.moon_disc.r, enh.moon_disc.g) > 0.0) {
        // the point on the moon's sphere seen in direction d
        let right = normalize(cross(m, vec3<f32>(0.0, 0.0, 1.0)) + vec3<f32>(1e-5, 0.0, 0.0));
        let up = cross(right, m);
        let q = vec2<f32>(dot(d, right), dot(d, up)) / r;
        let q2 = dot(q, q);
        let rim = 1.0 - smoothstep(0.92, 1.05, sqrt(q2));
        let nz = sqrt(max(1.0 - q2, 0.0));
        let n = normalize(right * q.x + up * q.y - m * nz);
        let sun_side = smoothstep(-0.04, 0.08, dot(n, normalize(camera.sun_dir.xyz)));
        // the seas: a few broad dark patches fixed on the face
        let sea = smoothstep(0.45, 0.7, cloud_fbm(q * 1.7 + vec2<f32>(3.1, 7.7)));
        let albedo = 1.0 - 0.38 * sea;
        // (as bright as the lit part's share of the irradiance spread over the disc; the
        // dark part keeps a trace of earthshine)
        let lit_share = max(0.5 + 0.5 * dot(-m, normalize(camera.sun_dir.xyz)), 0.03);
        let l = enh.moon_disc.rgb / (PI * r * r * lit_share) * (sun_side + 0.004) * albedo * rim;
        col = col + l * through;
    }
    // the stars
    let vis = enh.moon_disc.w;
    if (vis > 0.0 && d.z > 0.0 && stars_on()) {
        // the faintest that shows against the sky behind it (in the picture's own units): a
        // dark country sky shows thousands, a city's glow the few dozen brightest, a
        // twilight none
        let sky_l = dot(sky_table(d), vec3<f32>(0.2126, 0.7152, 0.0722)) * enh.exposure.x;
        let limit = clamp(sky_l * 90.0 + (1.0 - vis), 0.0, 1.2);
        let dark = 1.0 - smoothstep(0.03, 0.1, sky_l);
        if (dark > 0.0) {
            let stars = stars_light(d, dx, dy, 1.5, 1, limit);
            col = col + stars * dark * through / max(enh.exposure.x, 1e-6) * smoothstep(0.0, 0.15, d.z);
        }
    }
    return col;
}

