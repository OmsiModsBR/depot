// Enhanced graphics: the sky - the physical sky table, clouds lit by the sun and the sky,
// the sun's disc and the air - and the reflection probe drawn from it.

// Clouds: a ray-marched volume on the curved Earth, built the way Guerrilla's Horizon Zero
// Dawn clouds are (and bevy-volumetric-clouds and Frostbite after them):
// * the layer is a spherical shell (the weather's cloud height up, 1400 m deep; 1400-2800 m
//   when it names none) over the ground of an Earth of 6371 km, so
//   the clouds sink to the horizon and thin out into the distance as real ones do;
// * the shape map (clouds.rs: Perlin cut by Worley cells, repeating every 13 km) says where
//   the heaps stand and how much cover each needs to appear; its blue channel and a height
//   gradient round their tops and flatten their bases; the weather's cover (Cumulus 1-3,
//   Overcast) and the weather's own cloud picture nudge how much of it appears;
// * the detail volume (3-D Worley billows, repeating every 420 m) eats the edges, most at
//   the thin rims and least in the dense cores;
// * light: the sun through the cloud towards it (six steps growing 1.7 times, 1.4 km in
//   all) with Hillaire's approximation of multiple scattering (three octaves of weaker
//   extinction and a flatter phase), a two-lobe Henyey-Greenstein phase (a silver lining
//   towards the sun, a little back-scatter away from it), the sky's light from above and
//   the ground's from below by height, integrated per step the energy-conserving
//   Frostbite way; far clouds take on the air's colour;
// * a storm's cells (spec 006) stand on the layer's base and rise far above it, marched in
//   their own bounds and put in front of or behind the layer by distance (`storm_cells`).
// The sky cube keeps the result in a fixed world frame (lib.rs `SKY_CUBE_SIZE`): each
// redraw starts the steps at another random point and is blended into what is there, so
// the grain of a few dozen steps averages out over the frames.
const EARTH_R: f32 = 6371000.0;
const CLOUD_STEPS: i32 = 56;
// Extinction per metre of the densest cloud.
const CLOUD_SIGMA: f32 = 0.035;
const CLOUD_SHAPE_PERIOD: f32 = 13000.0;
const CLOUD_DETAIL_PERIOD: f32 = 420.0;
const CLOUD_DETAIL_STRENGTH: f32 = 0.3;
const CLOUD_EDGE_SOFTNESS: f32 = 0.12;
const CLOUD_BOTTOM_SOFTNESS: f32 = 0.2;
const CLOUD_MAX_DIST: f32 = 60000.0;
const CLOUD_MS_GAIN: f32 = 2.4;

// The layer's base and top (m over the render origin, `enh.cloud_layer`).
fn cloud_bottom() -> f32 {
    return enh.cloud_layer.x;
}

fn cloud_top() -> f32 {
    return enh.cloud_layer.y;
}

@group(1) @binding(6) var t_cloud_shape: texture_2d<f32>;
@group(1) @binding(7) var t_cloud_detail: texture_3d<f32>;
@group(1) @binding(8) var s_cloud: sampler;

// Where in its first step this pixel's ray starts (0..1; 0.5 for the reflection probe).
var<private> cloud_jitter: f32 = 0.5;

// A trip count the shader compiler cannot see through: `n`, plus the zero that
// `min(clouds.x, 0.0)` is wherever the clouds are drawn (cloud_layer leaves early below
// 0.001). With constant bounds, DirectX 12's compiler unrolled the 56 x 6 march into
// every entry point of this module and overflowed its stack (#324).
fn trips(n: i32) -> i32 {
    return n + i32(min(camera.clouds.x, 0.0));
}

fn linearstep(a: f32, b: f32, v: f32) -> f32 {
    return clamp((v - a) / (b - a), 0.0, 1.0);
}

// Height over the curved ground of the point t metres along d from the camera.
fn cloud_height(d: vec3<f32>, t: f32) -> f32 {
    return camera.cam_pos.z + eye_off.z + d.z * t + t * t * (1.0 - d.z * d.z) / (2.0 * EARTH_R);
}

// Distance along d at which the ray reaches height h over the curved ground (the far root
// when the camera is above h; -1 when it never does).
fn cloud_shell(d: vec3<f32>, h: f32) -> f32 {
    let a = (1.0 - d.z * d.z) / (2.0 * EARTH_R);
    let b = d.z;
    let c = camera.cam_pos.z + eye_off.z - h;
    if (a < 1e-12) {
        return select(-1.0, -c / b, abs(b) > 1e-6 && -c / b > 0.0);
    }
    let disc = b * b - 4.0 * a * c;
    if (disc < 0.0) {
        return -1.0;
    }
    let q = -0.5 * (b + select(-1.0, 1.0, b >= 0.0) * sqrt(disc));
    let r0 = q / a;
    let r1 = c / q;
    let lo = min(r0, r1);
    let hi = max(r0, r1);
    if (lo > 0.0) {
        return lo;
    }
    return select(-1.0, hi, hi > 0.0);
}

// The sun's irradiance at height z (as `cloud_height` gives it) in the cloud layer:
// between the base, middle and top of `enh.cloud_sun`.
fn cloud_sun_at(z: f32) -> vec3<f32> {
    let t = clamp((z - cloud_bottom()) / (cloud_top() - cloud_bottom()), 0.0, 1.0) * 2.0;
    return select(mix(enh.cloud_sun[1].rgb, enh.cloud_sun[2].rgb, t - 1.0), mix(enh.cloud_sun[0].rgb, enh.cloud_sun[1].rgb, t), t < 1.0);
}

// How much of the sky the weather covers here: its type (camera.clouds.x) and, over tens
// of kilometres, its own cloud picture.
fn cloud_coverage(p: vec2<f32>) -> f32 {
    let cover = camera.clouds.x;
    let uv = p / CLOUD_FIELD_TILE + camera.clouds.yz * (2500.0 / CLOUD_FIELD_TILE);
    let field = textureSampleLevel(t_clouds, s_repeat, uv * 0.35, 5.0).g;
    return clamp(0.3 + cover * 0.55 + (field - 0.5) * 0.25, 0.0, 1.0);
}

// The heap before its billows (h: 0 at the base, 1 at the top of the layer).
fn cloud_base_shape(p: vec3<f32>, h: f32, lod: f32) -> f32 {
    let drift = camera.clouds.yz * 2500.0;
    let s = textureSampleLevel(t_cloud_shape, s_cloud, (p.xy + drift) / CLOUD_SHAPE_PERIOD, lod);
    let lo = s.g - 1.0;
    // the heap narrows upwards (every heap: with the map's rounding alone, a heap where it
    // was small rose as a column with a flat lid against the top of the layer)
    let n = h * h * (0.7 + s.b) + pow(1.0 - h, 16.0);
    let m = (s.r - n - lo) / (1.0 - lo);
    return m * (linearstep(0.0, 0.1, h) - linearstep(0.6, 1.0, h));
}

// Extinction (1/m) at p; `detail` false for the light towards the sun far from the point.
fn cloud_sigma(p: vec3<f32>, h: f32, coverage: f32, lod: f32, detail: bool) -> f32 {
    if (h <= 0.0 || h >= 1.0) {
        return 0.0;
    }
    var m = cloud_base_shape(p, h, lod);
    // (the billows only take away)
    if (m + coverage - 1.0 <= 0.0) {
        return 0.0;
    }
    if (detail) {
        let drift = camera.clouds.yz * 2500.0 * 1.3;
        let q = vec3<f32>(p.xy + drift, p.z) / CLOUD_DETAIL_PERIOD;
        let dl = textureSampleLevel(t_cloud_detail, s_cloud, q, max(lod - 2.0, 0.0)).r;
        m = m - dl * smoothstep(1.0, 0.5, m) * CLOUD_DETAIL_STRENGTH;
    }
    m = smoothstep(0.0, CLOUD_EDGE_SOFTNESS, m + coverage - 1.0);
    m = m * min(h / CLOUD_BOTTOM_SOFTNESS, 1.0);
    return m * CLOUD_SIGMA;
}

// The way a ray towards d spends between heights lo and hi: from lo up to hi (camera under
// lo), from the camera to where it leaves (between them), or from hi down to lo (over hi);
// x < 0 or y <= x when it never does.
fn span_between(d: vec3<f32>, lo: f32, hi: f32) -> vec2<f32> {
    let cz = camera.cam_pos.z + eye_off.z;
    let tb = cloud_shell(d, lo);
    let tt = cloud_shell(d, hi);
    if (cz <= lo) {
        return vec2<f32>(tb, tt);
    } else if (cz < hi) {
        return vec2<f32>(0.0, select(tt, tb, d.z < 0.0 && tb > 0.0));
    }
    return vec2<f32>(tt, select(tt + 12000.0, tb, tb > 0.0));
}

// What a march through cloud has gathered: the light it sends towards the camera (before the
// air in front of it), how much of what is behind it shows, and where it is (the distances
// weighted by what each step shows; `front` where it first shows anything, -1 nowhere).
struct CloudHit {
    col: vec3<f32>,
    trans: f32,
    hit: f32,
    hit_w: f32,
    front: f32,
};

fn no_cloud() -> CloudHit {
    return CloudHit(vec3<f32>(0.0), 1.0, 0.0, 0.0, -1.0);
}

// The light a cloud scatters at a point towards the camera: the sun through the optical
// depth `od` towards it with Hillaire's (2016) octaves of multiple scattering (weaker
// extinction, weaker light, a flatter phase), and the sky's and the ground's light `amb`.
fn cloud_light(sun: vec3<f32>, od: f32, cos_sun: f32, amb: vec3<f32>) -> vec3<f32> {
    var direct = vec3<f32>(0.0);
    var a = 1.0;
    var b = 1.0;
    var c = 1.0;
    let octaves = trips(3);
    for (var o = 0; o < octaves; o = o + 1) {
        let phase = mix(hg_phase(cos_sun, 0.8 * c), hg_phase(cos_sun, -0.2 * c), 0.5);
        direct = direct + sun * a * phase * exp(-od * b);
        a = a * 0.5;
        b = b * 0.4;
        c = c * 0.5;
    }
    // (single scattering and three octaves hold only part of the light a cloud scatters on
    // inside it; a cumulus's sunlit side is about as bright as white paper in the sun, E/π,
    // which this factor brings it to)
    return direct * CLOUD_MS_GAIN + amb;
}

// Frostbite: the light scattered over a step of extinction sigma and length ds at distance
// t, dimmed by the cloud before it.
fn cloud_step(acc: ptr<function, CloudHit>, light: vec3<f32>, sigma: f32, ds: f32, t: f32) {
    let dt = exp(-sigma * ds);
    let w = (*acc).trans * (1.0 - dt);
    (*acc).col = (*acc).col + light * w;
    (*acc).hit = (*acc).hit + t * w;
    (*acc).hit_w = (*acc).hit_w + w;
    if ((*acc).front < 0.0) {
        (*acc).front = t;
    }
    (*acc).trans = (*acc).trans * dt;
}

// The fair-weather layer along d, from t0 to t1.
fn layer_march(d: vec3<f32>, t0: f32, t1: f32, pix: f32, sd: vec3<f32>, cos_sun: f32, sky_top: vec3<f32>, ground: vec3<f32>) -> CloudHit {
    var acc = no_cloud();
    if (camera.clouds.x <= 0.001 || t0 < 0.0 || t1 <= t0 || t0 > CLOUD_MAX_DIST) {
        return acc;
    }
    let ds = (t1 - t0) / f32(CLOUD_STEPS);
    // how many texels of the shape map a pixel spans where the ray meets the clouds
    let lod = log2(max(t0 * pix * f32(textureDimensions(t_cloud_shape).x) / CLOUD_SHAPE_PERIOD, 1.0));
    let coverage = cloud_coverage(cloud_ground(d, t0));
    var t = t0 + ds * cloud_jitter;
    let steps = trips(CLOUD_STEPS);
    for (var i = 0; i < steps; i = i + 1) {
        let p = vec3<f32>(cloud_ground(d, t), cloud_height(d, t));
        let h = (p.z - cloud_bottom()) / (cloud_top() - cloud_bottom());
        let sigma = cloud_sigma(p, h, coverage, lod, true);
        if (sigma > 1e-6) {
            // the sunlight reaching p through the cloud towards the sun
            var od = 0.0;
            var ls = 40.0;
            var lt = ls * 0.5;
            let light_steps = trips(6);
            for (var k = 0; k < light_steps; k = k + 1) {
                let q = p + sd * lt;
                let hq = (q.z - cloud_bottom()) / (cloud_top() - cloud_bottom());
                if (hq >= 1.0) {
                    break;
                }
                od = od + cloud_sigma(q, hq, coverage, lod + 1.0, k < 2) * ls;
                ls = ls * 1.7;
                lt = lt + ls;
            }
            let amb = mix(ground * 0.45 + sky_top * 0.55, sky_top * 1.1, clamp(h * 1.4, 0.0, 1.0));
            cloud_step(&acc, cloud_light(cloud_sun_at(p.z), od, cos_sun, amb), sigma, ds, t);
            if (acc.trans < 0.01) {
                break;
            }
        }
        t = t + ds;
    }
    return acc;
}

// --- a storm's cells (spec 006; `enh.storm`, sky/storm.rs): each a column of cloud from the
// layer's base up to its top, as wide as its base radius low down and narrowing to three
// quarters of it towards the top, where the anvil spreads out to its own radius, drawn out
// downwind, with the tower's crown rising a little above its flat top. The towers' heaps
// are the detail volume taken large (two sizes) and small (their edges), riding with the
// cell. A ray marches the two nearest cells it meets, each across the cylinder that bounds
// it (32 steps), with the sun four steps towards it (about 6 km) and the sky's light dimmed
// by the cloud above the point or beside it: under kilometres of cloud the base of a storm
// gets little of either and is dark (research R-2). As the layer's heaps, the light a cell
// scatters falls off towards its base (Schneider 2015: light that reaches the lower part has
// crossed more of the cloud; in a storm, of a cloud ten kilometres deep).
const CELL_STEPS: i32 = 32;
// The steps across the cell's bounds are long (a kilometre or so): a core of the cell goes
// opaque within a couple of hundred metres, so where one step met it or the next pixel's
// did not, it showed as a speckle over the whole cell. From the first cloud met the march
// goes on in steps of CELL_CLEAR_STEP (m) through clear air and, in the cloud, of
// CELL_FINE_STEP, each this much longer than the one before.
const CELL_CLEAR_STEP: f32 = 60.0;
const CELL_FINE_STEP: f32 = 25.0;
const CELL_FINE_GROWTH: f32 = 1.2;
const CELL_LIGHT_STEPS: i32 = 4;
// Extinction per metre of a cell's core.
const CELL_SIGMA: f32 = 0.02;
// The towers' heaps: their size, and how far (m) they push the cell's edge in or out.
const CELL_HEAP_PERIOD: f32 = 6500.0;
const CELL_HEAP_DEPTH: f32 = 1100.0;
const CELL_BILLOW_PERIOD: f32 = 2000.0;
const CELL_BILLOW_DEPTH: f32 = 450.0;
// The cell's lobes: its outline as a whole pushed in and out by up to about this share of
// its radius, in pieces of about a third of its size (the shape map's `b`, which lies about
// 0.31 +- 0.12), so that its base seen from under it is no disc.
const CELL_LOBE_PERIOD: f32 = 36000.0;
const CELL_LOBE_DEPTH: f32 = 0.3;
// How soft the cell's edge is (m).
const CELL_EDGE: f32 = 350.0;
// From how far off (m) a cell sinks into the haze, and where it is gone (`STORM_HAZE_FROM`
// and `STORM_REACH` of the renderer's storm, which drops the cells beyond).
const CELL_HAZE_FROM: f32 = 45000.0;
const CELL_REACH: f32 = 60000.0;
// How far the sky's light gets into a cell (m): it dims by e over this much cloud between the
// point and the top, or the cell's side, whichever is nearer (R-2).
const CELL_AMBIENT_DEPTH: f32 = 2500.0;

// One cell, grown by its strength: a young cell is lower and narrower, its anvil not yet
// out.
struct Cell {
    // xy the axis (m from the camera), z the base radius, w the top (m over the render origin)
    a: vec4<f32>,
    // x the anvil's radius, yz the way it leans, w how grown the cell is
    b: vec4<f32>,
    // its own offset into the billows
    key: vec3<f32>,
    // how much of it stands out of the haze (1 near .. 0 at CELL_REACH)
    vis: f32,
};

fn storm_cell(i: i32) -> Cell {
    let a = enh.storm[2 * i];
    let b = enh.storm[2 * i + 1];
    let g = smoothstep(0.0, 0.7, b.w);
    let bottom = cloud_bottom();
    let r = a.z * mix(0.6, 1.0, g);
    let top = bottom + max(a.w - bottom, 0.0) * mix(0.35, 1.0, g);
    let anvil = mix(r * 0.75, max(b.x, r * 0.75), g);
    let key = vec3<f32>(f32(i) * 0.37, f32(i) * 0.61, f32(i) * 0.23);
    let vis = 1.0 - smoothstep(CELL_HAZE_FROM, CELL_REACH, length(a.xy));
    return Cell(vec4<f32>(a.xy, r, top), vec4<f32>(anvil, b.yz, b.w), key, vis);
}

// How far up the anvil spreads (0 below it .. 1 at its full radius) at height fraction h.
fn cell_anvil(h: f32) -> f32 {
    return smoothstep(0.8, 0.92, h);
}

// The radius of the cell's column at height fraction h, and of the cloud there (its anvil's,
// higher up), and where that cloud's centre stands (m from the camera): the anvil's overhang
// is downwind, its upwind edge near the column's.
fn cell_radius(k: Cell, h: f32) -> vec2<f32> {
    let rc = k.a.z * mix(1.0, 0.75, smoothstep(0.25, 0.75, h));
    return vec2<f32>(rc, mix(rc, k.b.x, cell_anvil(h)));
}

fn cell_centre(k: Cell, r: vec2<f32>) -> vec2<f32> {
    return k.a.xy + k.b.yz * (r.y - r.x) * 0.8;
}

// How far out from its axis the cell can reach (m).
fn cell_bound(k: Cell) -> f32 {
    return max(k.a.z, k.b.x + (k.b.x - k.a.z * 0.75) * 0.8) * (1.0 + CELL_LOBE_DEPTH) + CELL_HEAP_DEPTH + CELL_BILLOW_DEPTH;
}

// Extinction (1/m) of cell k at p (xy m from the camera, z the height); `detail` false for
// the light towards the sun far from the point; `grow` how far (m) its edge and its base are
// pushed out (a long step looking for it, which must not step over it).
fn cell_sigma(k: Cell, p: vec3<f32>, lod: f32, detail: bool, grow: f32) -> f32 {
    let bottom = cloud_bottom();
    if (p.z + grow <= bottom || p.z >= k.a.w) {
        return 0.0;
    }
    let h = max(p.z - bottom, 0.0) / (k.a.w - bottom);
    let r = cell_radius(k, h);
    let from_axis = length(p.xy - cell_centre(k, r));
    if (from_axis > r.y * (1.0 + CELL_LOBE_DEPTH) + CELL_HEAP_DEPTH + CELL_BILLOW_DEPTH + grow) {
        return 0.0;
    }
    let anvil = cell_anvil(h);
    // the anvil's flat top, and the tower's crown over it near the axis
    let crown = 1.0 - smoothstep(0.25, 0.6, length(p.xy - k.a.xy) / k.a.z);
    let top = mix(0.95, 1.0, crown);
    if (h >= top) {
        return 0.0;
    }
    // the towers' heaps: the larger push the edge out and in, the anvil is smoother (spread
    // out by the wind at the top); the detail volume's values lie about 0.3 +- 0.1
    let w = vec3<f32>(p.xy - k.a.xy, p.z) + k.key * CELL_HEAP_PERIOD;
    let heap = textureSampleLevel(t_cloud_detail, s_cloud, w / CELL_HEAP_PERIOD, lod).r;
    let lobe = textureSampleLevel(t_cloud_shape, s_cloud, w.xy / CELL_LOBE_PERIOD, 0.0).b;
    var edge = r.y * (1.0 + (lobe - 0.31) * 2.5 * CELL_LOBE_DEPTH) - from_axis
        + (heap - 0.3) * 10.0 * CELL_HEAP_DEPTH * (1.0 - 0.7 * anvil);
    if (detail) {
        let billow = textureSampleLevel(t_cloud_detail, s_cloud, w / CELL_BILLOW_PERIOD, max(lod - 1.5, 0.0)).r;
        let small = textureSampleLevel(t_cloud_detail, s_cloud, w / CLOUD_DETAIL_PERIOD, max(lod - 3.0, 0.0)).r;
        edge = edge + ((billow - 0.3) * 10.0 * CELL_BILLOW_DEPTH - small * 250.0) * (1.0 - 0.6 * anvil);
    }
    var m = smoothstep(0.0, CELL_EDGE, edge + grow);
    // a flat base, a soft top, and an anvil of thin ice over its overhang
    m = m * linearstep(0.0, 150.0, p.z - bottom + grow) * (1.0 - linearstep(top - 0.03, top, h));
    m = m * (1.0 - 0.8 * anvil * clamp((from_axis - r.x) / max(r.y - r.x, 1.0), 0.0, 1.0));
    // (and far off, once the haze has nearly taken its colour, it thins away: `cell_march`)
    return m * CELL_SIGMA * smoothstep(0.0, 0.3, k.b.w) * clamp(k.vis / 0.3, 0.0, 1.0);
}

// The sun's irradiance at height z in a cell: the layer's, then towards the high layer's.
fn cell_sun_at(z: f32) -> vec3<f32> {
    let top = cloud_top();
    if (z <= top) {
        return cloud_sun_at(z);
    }
    return mix(enh.cloud_sun[2].rgb, enh.cloud_sun[3].rgb, clamp((z - top) / max(7000.0 - top, 1.0), 0.0, 1.0));
}

// Where along d the ray is inside cell k's bounds (x >= y: nowhere).
fn cell_span(k: Cell, d: vec3<f32>) -> vec2<f32> {
    let hs = span_between(d, cloud_bottom(), k.a.w);
    if (hs.x < 0.0 || hs.y <= hs.x || k.a.z <= 1.0 || k.a.w <= cloud_bottom() + 100.0) {
        return vec2<f32>(1.0, 0.0);
    }
    let round = cell_cylinder(k, eye_off.xy, d.xy);
    return vec2<f32>(max(max(round.x, hs.x), 0.0), min(min(round.y, hs.y), CLOUD_MAX_DIST + 6000.0));
}

// Where along a way from o (xy, m from the camera) along d the cylinder that bounds cell k
// round its axis is (x >= y: nowhere; d's height left out).
fn cell_cylinder(k: Cell, o: vec2<f32>, d: vec2<f32>) -> vec2<f32> {
    let q = o - k.a.xy;
    let rb = cell_bound(k);
    let a = dot(d, d);
    let b = dot(d, q);
    let c = dot(q, q) - rb * rb;
    if (a > 1e-8) {
        let disc = b * b - a * c;
        if (disc <= 0.0) {
            return vec2<f32>(1.0, 0.0);
        }
        let s = sqrt(disc);
        return vec2<f32>((-b - s) / a, (-b + s) / a);
    }
    return select(vec2<f32>(0.0, 1e9), vec2<f32>(1.0, 0.0), c > 0.0);
}

// Cell k marched along d from t0 to t1 into acc (what is in front of it already in there).
// `air` is the haze's light, which a far cell takes on (as a far mountain does: it does not
// thin into a pale sheet).
fn cell_march(acc: ptr<function, CloudHit>, k: Cell, d: vec3<f32>, t0: f32, t1: f32, pix: f32, sd: vec3<f32>, cos_sun: f32, sky_top: vec3<f32>, ground: vec3<f32>, air: vec3<f32>) {
    let bottom = cloud_bottom();
    var ds = (t1 - t0) / f32(CELL_STEPS);
    let texels = f32(textureDimensions(t_cloud_detail).x);
    var t = t0 + ds * cloud_jitter;
    var coarse = ds > CELL_CLEAR_STEP;
    var in_ds = CELL_FINE_STEP;
    let steps = trips(CELL_STEPS);
    for (var i = 0; i < steps; i = i + 1) {
        if (t > t1) {
            break;
        }
        let p = vec3<f32>(eye_off.xy + d.xy * t, cloud_height(d, t));
        let lod = log2(max(t * pix * texels / CELL_HEAP_PERIOD, 1.0));
        // (the long steps look for the cell's heaps alone, grown by a step: thinner than a
        // step, they were met by one pixel's steps and missed by the next one's)
        let sigma = cell_sigma(k, p, lod, !coarse, select(0.0, ds * 0.6, coarse));
        if (sigma > 1e-6 && coarse) {
            // the cell is within a step: on from here in short steps, as many as the march
            // has (the long ones spent finding it took them from the cloud's)
            coarse = false;
            ds = CELL_CLEAR_STEP;
            t = t + ds * (cloud_jitter - 1.0);
            i = -1 - CELL_STEPS / 2;
            continue;
        }
        if (sigma > 1e-6) {
            // the sunlight reaching p through the cell towards the sun
            var od = 0.0;
            var ls = 250.0;
            var lt = ls * 0.5;
            let light_steps = trips(CELL_LIGHT_STEPS);
            for (var j = 0; j < light_steps; j = j + 1) {
                od = od + cell_sigma(k, p + sd * lt, lod + 1.0, j < 1, 0.0) * ls;
                ls = ls * 2.4;
                lt = lt + ls;
            }
            // the sky's light, through the cloud above the point or beside it
            let h = (p.z - bottom) / (k.a.w - bottom);
            let r = cell_radius(k, h);
            let side = max(r.y - length(p.xy - cell_centre(k, r)), 0.0) * 1.5;
            let amb = mix(ground * 0.45 + sky_top * 0.55, sky_top * 1.1, clamp(h * 1.4, 0.0, 1.0))
                * exp(-min(k.a.w - p.z, side) / CELL_AMBIENT_DEPTH);
            let low = mix(0.3, 1.0, smoothstep(0.0, 0.5, h));
            let lit = cloud_light(cell_sun_at(p.z), od, cos_sun, amb) * low;
            cloud_step(acc, mix(air, lit, k.vis), sigma, ds, t);
            if ((*acc).trans < 0.01) {
                // (kilometres of cloud lie behind: nothing gets through, the sun's disc
                // included, of which a hundredth still shone white)
                (*acc).trans = 0.0;
                break;
            }
        }
        t = t + ds;
        if (!coarse) {
            // (short steps in the cloud, longer the deeper they go, and steps of
            // CELL_CLEAR_STEP through the clear air before it or between its heaps)
            ds = select(CELL_CLEAR_STEP, in_ds, sigma > 1e-6);
            in_ds = select(in_ds, in_ds * CELL_FINE_GROWTH, sigma > 1e-6);
        }
    }
}

// --- a storm's rain shafts (spec 006, p4): under each cell's base a curtain of rain down to
// the ground, grey with the light under the storm, as wide as the shaft the game rains in
// (`STORM_SHAFT_RADIUS` of the base radius, fading out over its edge as `shaft_rain` there
// does) and leaning downwind, its foot `STORM_SHAFT_LEAN` x the base's height from under
// the cell. Each is a vertical cylinder taken at the height the ray passes it, crossed in
// one step: the rain's density along the ray from the chords through four rings across its
// edge, streaked (the rain falls in bands, denser and thinner, side by side). A few
// kilometres of a grown cell's rain hide what lies behind.
const SHAFT_RADIUS: f32 = 0.6;
const SHAFT_LEAN: f32 = 0.25;
const SHAFT_EDGE: f32 = 1600.0;
const SHAFT_SIGMA: f32 = 0.0005;
// how much of the sky's and the ground's light the rain under a storm's dark base gives off
const SHAFT_LIGHT: f32 = 0.45;

// Where along d the ray is under the cells' base (x >= y: nowhere): from the camera up to
// the base, or from where it comes down through it (the camera above the base).
fn shaft_span(d: vec3<f32>) -> vec2<f32> {
    let cz = camera.cam_pos.z + eye_off.z;
    let far = CLOUD_MAX_DIST + 6000.0;
    let tb = cloud_shell(d, cloud_bottom());
    if (cz < cloud_bottom()) {
        return vec2<f32>(0.0, select(far, min(tb, far), tb > 0.0));
    }
    return select(vec2<f32>(1.0, 0.0), vec2<f32>(tb, far), tb > 0.0 && d.z < 0.0);
}

// Where along d (between span.x and span.y) the ray is within `r` of the axis at `c` (m
// from the camera; x >= y: nowhere).
fn shaft_chord(c: vec2<f32>, r: f32, d: vec3<f32>, span: vec2<f32>) -> vec2<f32> {
    let q = eye_off.xy - c;
    let a = max(dot(d.xy, d.xy), 1e-8);
    let b = dot(d.xy, q);
    let disc = b * b - a * (dot(q, q) - r * r);
    if (disc <= 0.0) {
        return vec2<f32>(1.0, 0.0);
    }
    let s = sqrt(disc);
    return vec2<f32>(max((-b - s) / a, span.x), min((-b + s) / a, span.y));
}

// The rain shafts of the storm's cells along d, within `span` (`shaft_span`), into acc, the
// nearer cells first.
fn rain_shafts(acc: ptr<function, CloudHit>, d: vec3<f32>, span: vec2<f32>, sky_top: vec3<f32>, ground: vec3<f32>, air: vec3<f32>) {
    let n = min(i32(enh.storm_info.x), 8);
    let bottom = cloud_bottom();
    let amb = ground * 0.45 + sky_top * 0.55;
    let grey = vec3<f32>(dot(amb, vec3<f32>(0.2126, 0.7152, 0.0722))) * SHAFT_LIGHT;
    for (var i = 0; i < n; i = i + 1) {
        let a = enh.storm[2 * i];
        let b = enh.storm[2 * i + 1];
        let r = a.z * SHAFT_RADIUS;
        if (r <= 1.0 || b.w <= 0.0) {
            continue;
        }
        let core = r - min(max(r * 0.25, SHAFT_EDGE), r);
        // the height the ray passes the shaft at, and the shaft's axis there
        let whole = shaft_chord(a.xy, r, d, span);
        if (whole.y <= whole.x) {
            continue;
        }
        let z = cloud_height(d, 0.5 * (whole.x + whole.y));
        let axis = a.xy + b.yz * max(bottom - z, 0.0) * SHAFT_LEAN;
        let outer = shaft_chord(axis, r, d, span);
        if (outer.y <= outer.x) {
            continue;
        }
        // (the rain fading out across the edge: the chords through the rings it fades over)
        var len = 0.0;
        for (var j = 0; j < 4; j = j + 1) {
            let c = shaft_chord(axis, core + (r - core) * (f32(j) + 0.5) * 0.25, d, span);
            len = len + max(c.y - c.x, 0.0) * 0.25;
        }
        let t = 0.5 * (outer.x + outer.y);
        let streak = 0.55 + cloud_fbm((eye_off.xy + d.xy * t - axis) / 600.0 + vec2<f32>(f32(i) * 7.3));
        let vis = 1.0 - smoothstep(CELL_HAZE_FROM, CELL_REACH, length(a.xy));
        cloud_step(acc, mix(air, grey, vis), SHAFT_SIGMA * min(b.w, 1.0) * streak, len, t);
    }
}

// The storm's cells along d: the two nearest the ray meets, the nearer first, and their
// rain shafts.
fn storm_cells(d: vec3<f32>, pix: f32, sd: vec3<f32>, cos_sun: f32, sky_top: vec3<f32>, ground: vec3<f32>) -> CloudHit {
    var acc = no_cloud();
    var first = -1;
    var second = -1;
    var s_first = vec2<f32>(1.0, 0.0);
    var s_second = vec2<f32>(1.0, 0.0);
    let n = min(i32(enh.storm_info.x), 8);
    let air = cell_air(d);
    // (under the base the shafts stand in front of the cells; over it, behind them)
    let shafts = shaft_span(d);
    let under = camera.cam_pos.z + eye_off.z < cloud_bottom();
    if (under && shafts.y > shafts.x) {
        rain_shafts(&acc, d, shafts, sky_top, ground, air);
    }
    for (var i = 0; i < n; i = i + 1) {
        let s = cell_span(storm_cell(i), d);
        if (s.y <= s.x) {
            continue;
        }
        if (first < 0 || s.x < s_first.x) {
            second = first;
            s_second = s_first;
            first = i;
            s_first = s;
        } else if (second < 0 || s.x < s_second.x) {
            second = i;
            s_second = s;
        }
    }
    if (first >= 0) {
        cell_march(&acc, storm_cell(first), d, s_first.x, s_first.y, pix, sd, cos_sun, sky_top, ground, air);
    }
    if (second >= 0 && acc.trans >= 0.01) {
        cell_march(&acc, storm_cell(second), d, s_second.x, s_second.y, pix, sd, cos_sun, sky_top, ground, air);
    }
    if (!under && shafts.y > shafts.x && acc.trans >= 0.01) {
        rain_shafts(&acc, d, shafts, sky_top, ground, air);
    }
    return acc;
}

// The light of the air in front of a far cell along d: the sky's near the horizon in that
// direction, as `air_of` takes it (towards the sun the sky behind a tall cell is the bright
// glow round the sun, which no 20 km of air in front of it gives off).
fn cell_air(d: vec3<f32>) -> vec3<f32> {
    return sky_table(normalize(vec3<f32>(d.x, d.y, max(d.z, 0.0) * 0.3 + 0.03)));
}

// What the air in front of a cloud along d makes of it, seen in front of `below`: rgb its
// light (pre-multiplied), a how much it covers. Far clouds take on the colour of the air in
// front of them; the `layer`'s fade out beyond 40 km (a storm's cells are faded by the
// weather side).
fn cloud_in_air(c: CloudHit, d: vec3<f32>, below: vec3<f32>, fallback: f32, layer: bool, horizon_fade: f32) -> vec4<f32> {
    let dist = select(fallback, c.hit / max(c.hit_w, 1e-4), c.hit_w > 1e-4);
    // (a storm's towers rise out of the haze: the air in front of them thins with height,
    // 2.5 km a factor of e, as the haze near the ground does)
    let cz = camera.cam_pos.z + eye_off.z;
    let tau = select(layer_depth(1.0 / 16000.0, 1.0 / 2500.0, cz, cloud_height(d, dist), dist), dist / 22000.0, layer);
    let aerial = 1.0 - exp(-tau);
    let fade = select(1.0, 1.0 - smoothstep(40000.0, CLOUD_MAX_DIST, dist), layer) * horizon_fade;
    let a = (1.0 - c.trans) * fade;
    // (the air's own light is the sky's near the horizon in that direction for a cell:
    // the glow round the sun washed it out)
    let haze = select(cell_air(d), below, layer);
    return vec4<f32>(mix(c.col, haze * (1.0 - c.trans), aerial) * fade, a);
}

// The clouds towards d in front of `below` (the sky behind them): rgb the picture, a how
// much the clouds cover.
fn cloud_layer(d: vec3<f32>, below: vec3<f32>, pix: f32) -> vec4<f32> {
    let cz = camera.cam_pos.z + eye_off.z;
    let bottom = cloud_bottom();
    let top = cloud_top();
    let storm = enh.storm_info.x >= 1.0;
    // (from above the base the layer is seen from inside or from over it, and the clouds
    // lie below the horizon too)
    if ((camera.clouds.x <= 0.001 && !storm) || (d.z <= -0.01 && cz <= bottom)) {
        return vec4<f32>(below, 0.0);
    }
    let sd = normalize(camera.sun_dir.xyz);
    // a closed cover (or a sky that rain or snow falls from) is the grey deck of the table
    let closed = max(smoothstep(0.85, 1.0, camera.clouds.x), enh.weather.w);
    // (the sun before the clouds - at their own height, through the air from up there:
    // how much of it the cover lets through, lights.w, is what this march works out itself)
    let sky_top = sh_open(vec3<f32>(0.0, 0.0, 1.0)) / PI;
    let ground = sh_open(vec3<f32>(0.0, 0.0, -1.0)) / PI;
    let cos_sun = dot(d, sd);
    // the storm's cells first: the layer behind one that hides everything is not marched
    let cells = storm_cells(d, pix, sd, cos_sun, sky_top, ground);
    let span = span_between(d, bottom, top);
    let t0 = span.x;
    if (cells.hit_w <= 0.0 && (t0 < 0.0 || span.y <= t0 || t0 > CLOUD_MAX_DIST)) {
        return vec4<f32>(below, 0.0);
    }
    var t1 = min(span.y, min(t0 + 12000.0, CLOUD_MAX_DIST + 6000.0));
    if (cells.trans < 0.01) {
        t1 = min(t1, cells.front + 1500.0);
    }
    let layer = layer_march(d, t0, t1, pix, sd, cos_sun, sky_top, ground);
    let horizon_fade = select(smoothstep(-0.01, 0.02, d.z), 1.0, cz > bottom);
    let l = cloud_in_air(layer, d, below, t0, true, horizon_fade);
    let c = cloud_in_air(cells, d, below, cells.front, false, horizon_fade);
    // the nearer in front of the farther
    let layer_dist = select(t0, layer.hit / max(layer.hit_w, 1e-4), layer.hit_w > 1e-4);
    let cell_dist = select(1e9, cells.hit / max(cells.hit_w, 1e-4), cells.hit_w > 1e-4);
    // (heaps of the layer reach into a cell: within a kilometre or two of each other the
    // two orders are blended, which went from one to the other pixel by pixel as the
    // steps' start points told the distances apart, a speckle round every such heap)
    let layer_first = smoothstep(-1500.0, 1500.0, cell_dist - layer_dist);
    let a = 1.0 - (1.0 - l.a) * (1.0 - c.a);
    let over = mix(c.rgb + (1.0 - c.a) * l.rgb, l.rgb + (1.0 - l.a) * c.rgb, layer_first);
    var col = over + (1.0 - a) * below;
    let deck = below * (0.75 + 0.35 * cloud_cover_at(cloud_ground(d, max(t0, 1.0)), 4.0).x);
    col = mix(col, deck, closed);
    // the high, thin layer
    let drift = camera.clouds.yz * 2500.0;
    let t_hi = 7000.0 / max(d.z, 0.02);
    let p_hi = cloud_ground(d, t_hi);
    let hi = cloud_fbm((p_hi + drift * 1.7) / 2500.0);
    // (and the veil of the weather, as thick as its optical depth along the view makes it,
    // fibrous where the high layer's texture is)
    let veil = enh.cloud_sun[0].w;
    let veil_cover = (1.0 - exp(-veil / max(d.z, 0.08) * (0.55 + 0.45 * hi))) * 0.8;
    let hi_cover = max(clamp((hi - 0.6 + camera.clouds.x * 0.2) * 2.0, 0.0, 1.0) * 0.35, veil_cover) * clamp(d.z * 8.0, 0.0, 1.0) * (1.0 - a) * (1.0 - closed);
    // (lit by the sun at its own height, through thin ice: forward scattering towards the
    // sun, a dull grey away from it)
    let hi_sun = enh.cloud_sun[3].rgb * (0.12 + 0.5 * hg_phase(cos_sun, 0.6) * 4.0 * PI * 0.25);
    col = mix(col, (hi_sun * (1.0 - closed) / PI + sky_top) * 0.9, hi_cover);
    return vec4<f32>(col, max(max(a, hi_cover), closed));
}

// Sky radiance towards d without the sun's disc: the table, the clouds, the air.
fn sky_radiance(d: vec3<f32>, pix: f32) -> vec3<f32> {
    var col = sky_table(d);
    let c = cloud_layer(d, col, pix);
    col = c.rgb;
    // the weather's fog along the whole way to the horizon (the clear air is in the table
    // already: taken again, it whitened the whole sky)
    let h0 = camera.cam_pos.z - enh.fog.z;
    let dist = 30000.0;
    let a = air_of(d, dist, h0, h0 + dist * max(d.z, 0.0), 0.0);
    return col * a.a + a.rgb;
}

// --- the reflection probe: a cube map of the sky seen from the camera, drawn now and then
// and blurred into its mip levels for rough surfaces (divided by the table scale, which
// the main pass multiplies back in).
struct ProbeParams {
    // x first face of this pass (0 or 3), y roughness, z face size of level 0, w level
    p: vec4<f32>,
};
@group(0) @binding(15) var<uniform> probe: ProbeParams;
@group(0) @binding(16) var t_probe_src: texture_cube<f32>;

// Direction of a texel of cube face f (u, v in -1..1, v down), in cube coordinates.
fn face_dir(f: i32, u: f32, v: f32) -> vec3<f32> {
    var c = vec3<f32>(-u, -v, -1.0);
    switch f {
        case 0: { c = vec3<f32>(1.0, -v, -u); }
        case 1: { c = vec3<f32>(-1.0, -v, u); }
        case 2: { c = vec3<f32>(u, 1.0, v); }
        case 3: { c = vec3<f32>(u, -1.0, -v); }
        case 4: { c = vec3<f32>(u, -v, 1.0); }
        default: {}
    }
    return normalize(c);
}

fn cube_to_world(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(c.x, c.z, c.y);
}

struct ProbeOut {
    @location(0) a: vec4<f32>,
    @location(1) b: vec4<f32>,
    @location(2) c: vec4<f32>,
};

struct FsIn {
    @builtin(position) clip: vec4<f32>,
};

@vertex
fn vs_probe(@builtin(vertex_index) i: u32) -> FsIn {
    return FsIn(fullscreen_vertex(i).clip);
}

fn probe_sky(f: i32, uv: vec2<f32>) -> vec4<f32> {
    let c = face_dir(f, uv.x, uv.y);
    let d = cube_to_world(c);
    var col: vec3<f32>;
    if (d.z >= 0.0) {
        // the sky cube (lib.rs binds it as level 0's source), already divided by the table
        // scale: marching the clouds again for the probe took 3.4 ms every time it was drawn
        return vec4<f32>(textureSampleLevel(t_probe_src, s_lin, c, 0.0).rgb, 1.0);
    } else {
        // below the horizon: the table's distant ground, with the houses and trees of a
        // town darkening the band just under the horizon
        col = sky_table(d);
        let band = smoothstep(0.02, 0.25, -d.z);
        col = mix(col, enh.ground.rgb * 0.8, 1.0 - band * 0.6);
    }
    return vec4<f32>(col / max(enh.ground.w, 1e-8), 1.0);
}

@fragment
fn fs_probe_sky(in: FsIn) -> ProbeOut {
    let size = probe.p.z;
    let uv = in.clip.xy / size * 2.0 - vec2<f32>(1.0);
    let f0 = i32(probe.p.x);
    return ProbeOut(probe_sky(f0, uv), probe_sky(f0 + 1, uv), probe_sky(f0 + 2, uv));
}

fn radical_inverse(i: u32) -> f32 {
    var b = i;
    b = (b << 16u) | (b >> 16u);
    b = ((b & 0x55555555u) << 1u) | ((b & 0xAAAAAAAAu) >> 1u);
    b = ((b & 0x33333333u) << 2u) | ((b & 0xCCCCCCCCu) >> 2u);
    b = ((b & 0x0F0F0F0Fu) << 4u) | ((b & 0xF0F0F0F0u) >> 4u);
    b = ((b & 0x00FF00FFu) << 8u) | ((b & 0xFF00FF00u) >> 8u);
    return f32(b) * 2.3283064365386963e-10;
}

// GGX-filtered radiance around n (the split-sum assumption: view = normal), sampling the
// sharper levels at a lod that matches each sample's footprint.
fn prefilter(n: vec3<f32>) -> vec3<f32> {
    let rough = probe.p.y;
    let a = rough * rough;
    let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.z) < 0.999);
    let tx = normalize(cross(up, n));
    let ty = cross(n, tx);
    let count = 32u;
    let texel_sa = 4.0 * PI / (6.0 * probe.p.z * probe.p.z);
    var sum = vec3<f32>(0.0);
    var wsum = 0.0;
    for (var i = 0u; i < count; i = i + 1u) {
        let xi = vec2<f32>(f32(i) / f32(count), radical_inverse(i));
        let phi = 2.0 * PI * xi.x;
        let cos_t = sqrt((1.0 - xi.y) / (1.0 + (a * a - 1.0) * xi.y));
        let sin_t = sqrt(1.0 - cos_t * cos_t);
        let h = tx * (cos(phi) * sin_t) + ty * (sin(phi) * sin_t) + n * cos_t;
        let l = 2.0 * dot(n, h) * h - n;
        let nl = dot(n, l);
        if (nl <= 0.0) {
            continue;
        }
        let nh = max(dot(n, h), 0.0);
        let d2 = nh * nh * (a * a - 1.0) + 1.0;
        let dd = a * a / (PI * d2 * d2);
        let pdf = dd * 0.25;
        let sample_sa = 1.0 / (f32(count) * pdf + 1e-4);
        let lod = clamp(0.5 * log2(sample_sa / texel_sa) + 1.0, 0.0, probe.p.w - 1.0);
        sum = sum + textureSampleLevel(t_probe_src, s_lin, l, lod).rgb * nl;
        wsum = wsum + nl;
    }
    return sum / max(wsum, 1e-4);
}

@fragment
fn fs_probe_filter(in: FsIn) -> ProbeOut {
    let size = probe.p.z / pow(2.0, probe.p.w);
    let uv = in.clip.xy / size * 2.0 - vec2<f32>(1.0);
    let f0 = i32(probe.p.x);
    return ProbeOut(
        vec4<f32>(prefilter(face_dir(f0, uv.x, uv.y)), 1.0),
        vec4<f32>(prefilter(face_dir(f0 + 1, uv.x, uv.y)), 1.0),
        vec4<f32>(prefilter(face_dir(f0 + 2, uv.x, uv.y)), 1.0),
    );
}

// One face of the sky cube: the sky radiance (the table, the clouds, the air) divided by the
// table scale, and the cloud cover in alpha (the sun's disc is hidden by it).
@fragment
fn fs_sky_cube(in: FsIn) -> @location(0) vec4<f32> {
    let size = probe.p.z;
    let uv = in.clip.xy / size * 2.0 - vec2<f32>(1.0);
    let d = cube_to_world(face_dir(i32(probe.p.x), uv.x, uv.y));
    let pix = 1.4 / size;
    // a new start point for the steps each redraw (p.y counts the redraws): interleaved
    // gradient noise over the face, shifted by the golden ratio
    let ign = fract(52.9829189 * fract(dot(in.clip.xy, vec2<f32>(0.06711056, 0.00583715))));
    cloud_jitter = fract(ign + probe.p.y * 0.61803399);
    eye_off = enh.eye.xyz;
    var col = sky_table(d);
    let c = cloud_layer(d, col, pix);
    col = c.rgb;
    let h0 = camera.cam_pos.z + eye_off.z - enh.fog.z;
    let dist = 30000.0;
    let a = air_of(d, dist, h0, h0 + dist * max(d.z, 0.0), 0.0);
    col = col * a.a + a.rgb;
    return vec4<f32>(col / max(enh.ground.w, 1e-8), c.a);
}

// --- the clouds' shade map (sky/cloud_shade.rs): for each texel of a square laid on the base
// of the cloud layer, how much of the sun's light gets through the layer, and through a
// storm's cells, along the way to the sun. The same heaps the sky draws (`cloud_sigma`, their cover cut by the weather's own
// picture, with their billows), 24 steps through the layer. (The billows only take away;
// left out and made up for by a cover cut by 0.15 everywhere, every heap thinner than that
// cut lost its shadow: Cumulus 1 shaded nothing, Cumulus 2 a twentieth of the ground, while
// the sky showed them.) `probe.p` is, for this pass: xy the square's centre in the clouds'
// frame (world coordinates modulo CLOUD_ORIGIN_PERIOD, as `cloud_ground` gives them), z and
// w the heights of the layer's base and top.
const SHADE_TEXELS: f32 = 1024.0;
const SHADE_SIZE: f32 = 12000.0;
const SHADE_STEPS: i32 = 24;
// The light the map is drawn for: the sun, or the moon by night (xyz, towards it); and the
// way from the camera to the square's centre (xy, m), which a storm's cells are placed from.
struct ShadeLight {
    dir: vec4<f32>,
    shift: vec4<f32>,
};
@group(0) @binding(18) var<uniform> shade_light: ShadeLight;
// Steps along the light through a storm's cell: they are kilometres deep and nearly opaque
// in their core, their heaps alone matter for the shade.
const CELL_SHADE_STEPS: i32 = 12;

// The optical depth of the storm's cells along s from o (xy m from the camera, z the cloud
// base): the cells as the sky draws them, their heaps without the billows.
fn cells_depth(o: vec3<f32>, s: vec3<f32>) -> f32 {
    var od = 0.0;
    let n = min(i32(enh.storm_info.x), 8);
    for (var i = 0; i < n; i = i + 1) {
        let k = storm_cell(i);
        let round = cell_cylinder(k, o.xy, s.xy);
        let t0 = max(round.x, 0.0);
        let t1 = min(round.y, (k.a.w - o.z) / s.z);
        if (t1 <= t0) {
            continue;
        }
        let ds = (t1 - t0) / f32(CELL_SHADE_STEPS);
        let steps = trips(CELL_SHADE_STEPS);
        for (var j = 0; j < steps; j = j + 1) {
            let p = o + s * (t0 + (f32(j) + 0.5) * ds);
            od = od + cell_sigma(k, p, 0.0, false, 0.0) * ds;
        }
        if (od > 12.0) {
            break;
        }
    }
    return od;
}

@fragment
fn fs_cloud_shade(in: FsIn) -> @location(0) vec4<f32> {
    let s = normalize(shade_light.dir.xyz);
    let storm = enh.storm_info.x >= 1.0;
    if (s.z <= 0.02 || (camera.clouds.x <= 0.001 && !storm)) {
        return vec4<f32>(1.0);
    }
    let base = probe.p.z;
    let thick = probe.p.w - base;
    let from_centre = (in.clip.xy / SHADE_TEXELS - vec2<f32>(0.5)) * SHADE_SIZE;
    let xy = probe.p.xy + from_centre;
    var od = 0.0;
    if (camera.clouds.x > 0.001) {
        let steps = trips(SHADE_STEPS);
        let ds = min(thick / s.z, 12000.0) / f32(steps);
        for (var k = 0; k < steps; k = k + 1) {
            let t = (f32(k) + 0.5) * ds;
            let p = vec3<f32>(xy + s.xy * t, base + s.z * t);
            od = od + cloud_sigma(p, s.z * t / thick, cloud_coverage(p.xy), 0.0, true) * ds;
        }
    }
    if (storm) {
        od = od + cells_depth(vec3<f32>(shade_light.shift.xy + from_centre, base), s);
    }
    return vec4<f32>(exp(-od), 0.0, 0.0, 1.0);
}
