//! The weather of a session: its `.owt` file, the sky and clouds it makes, and how wet the streets are.

use crate::core::cli::Args;
use crate::core::startup::{CLOUDS, FAIR_CLOUDS, STORM_CLOUDS};
use crate::weather::lightning::{FlashKind, LitFlash};
use crate::weather::storm::{NearCell, Storm, MAX_CELLS, NEAR};
use crate::world::lights;
use crate::world::scene;
pub(crate) use omsi_content::weather::psychro::{
    absolute_humidity_of_relative as absolute_humidity, dew_point_of_relative as dew_point_c,
};
use omsi_content::weather::CloudKind;
use omsi_render::{Renderer, Scene};
use std::path::Path;

pub(crate) use omsi_launcher_lib::weather::{custom_weather, CustomWeather};

/// Weather from `--weather`, else the clear-sky default.
pub(crate) fn load_weather(args: &Args) -> omsi_content::weather::Weather {
    // no weather chosen, or `natural`: the physical model (weather_model.rs)
    if crate::weather::weather_model::is_natural(args.weather.as_deref()) {
        let w = crate::weather::weather_model::start(&crate::core::situation::start_clock(args));
        scene::SNOW_WEATHER.store(w.snow, std::sync::atomic::Ordering::Relaxed);
        omsi_sim::host::set_ambient_weather(w.temp.0, w.temp.1);
        return w;
    }
    crate::weather::weather_model::stop();
    let rel = chosen_weather(args);
    if let Some(w) = CustomWeather::parse(&rel).map(|c| c.to_weather()) {
        log::info!(
            "weather custom: fog range {} m, precip {:?}, temp {:?}",
            w.fog.0,
            w.precip,
            w.temp
        );
        scene::SNOW_WEATHER.store(w.snow, std::sync::atomic::Ordering::Relaxed);
        omsi_sim::host::set_ambient_weather(w.temp.0, w.temp.1);
        return w;
    }
    let loaded = read_weather(args, &rel);
    match loaded {
        Ok(w) => {
            log::info!(
                "weather {}: fog range {} m, precip {:?}, temp {:?}",
                w.name,
                w.fog.0,
                w.precip,
                w.temp
            );
            let mut w = w;
            with_fair_weather_clouds(&mut w, args.weather.is_none());
            // the vehicles ask for it while they go onto the GPU (the snow on the panes)
            scene::SNOW_WEATHER.store(w.snow, std::sync::atomic::Ordering::Relaxed);
            // and their {init} reads the temperature
            omsi_sim::host::set_ambient_weather(w.temp.0, w.temp.1);
            w
        }
        Err(e) => {
            log::warn!("weather {rel}: {e}");
            scene::SNOW_WEATHER.store(false, std::sync::atomic::Ordering::Relaxed);
            omsi_content::weather::Weather {
                fog: (50000.0, 1.0),
                ..Default::default()
            }
        }
    }
}

/// No weather chosen: the clear default (#CAVOK, no cloud at all) gets a few fair-weather
/// cumulus clouds - a sky without a single cloud was the first thing that looked wrong (not
/// under DirectX9: OMSI 2's sky). Whether clouds are drawn at all is the `clouds` setting's,
/// read for each picture (`clouds_of`), so the weather is the same either way and the setting
/// can change while the game runs.
pub fn with_fair_weather_clouds(w: &mut omsi_content::weather::Weather, unchosen: bool) {
    if unchosen
        && FAIR_CLOUDS.load(std::sync::atomic::Ordering::Relaxed)
        && w.clouds.0.trim().starts_with("-1")
    {
        w.clouds = ("Cumulus 1".into(), 100.0);
    }
}

/// The weather file `args` choose (a cycle's or no choice: the clear #CAVOK).
fn chosen_weather(args: &Args) -> String {
    args.weather
        .clone()
        .filter(|w| !crate::weather::weather_cycle::is_cycle(Some(w)))
        .unwrap_or_else(|| "Weather/#CAVOK.owt".into())
}

/// The weather `rel` names, read and nothing more: a report the host or server tells, a
/// station's METAR (`metar:<ICAO>`) or an .owt file.
fn read_weather(
    args: &Args,
    rel: &str,
) -> Result<omsi_content::weather::Weather, omsi_cfg::CfgError> {
    // OMSI 2's current weather: `metar:<ICAO>` fetches the airport's report
    if rel.starts_with(REPORT) {
        // a report the host or server tells (see `report_wire`): its values, no download
        Ok(from_report(rel).unwrap_or_else(|| omsi_content::weather::from_metar("", "CAVOK")))
    } else {
        match rel
            .strip_prefix("metar:")
            .or_else(|| rel.strip_prefix("METAR:"))
        {
            Some(icao) => Ok(fetch_metar(icao.trim())),
            None => omsi_content::weather::Weather::load(&omsi_cfg::resolve_path(&args.root, rel)),
        }
    }
}

/// Whether the weather `args` choose has snow, and snow on the road - without starting the
/// weather model or telling the vehicles and the sky (as [`load_weather`] does): the season
/// of the textures asks for it before the session's weather is loaded, and for another
/// player's weather too.
pub fn weather_snow(args: &Args) -> (bool, bool) {
    let w = if crate::weather::weather_model::is_natural(args.weather.as_deref()) {
        crate::weather::weather_model::WeatherModel::new(
            &crate::core::situation::start_clock(args),
            &omsi_sim::daylight::place(),
        )
        .weather()
    } else {
        let rel = chosen_weather(args);
        match CustomWeather::parse(&rel) {
            Some(c) => c.to_weather(),
            None => read_weather(args, &rel).unwrap_or_default(),
        }
    };
    (w.snow, w.snow_on_road)
}

/// The stars of `helper\stars.dat` laid out for the sky shaders; None (the sky without stars)
/// when the file is not there. A line that holds no star is left out and named in the log.
fn star_map(root: &std::path::Path) -> Option<omsi_content::StarMap> {
    let p = omsi_cfg::resolve_path(root, "helper\\stars.dat");
    let catalog = match omsi_content::StarCatalog::load(&p) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("stars {}: {e}", p.display());
            return None;
        }
    };
    for (line, what) in &catalog.skipped {
        log::warn!("stars {} line {line}: {what}", p.display());
    }
    let map = omsi_content::StarMap::new(&catalog, omsi_content::stars::STAR_MAP_CELLS);
    log::info!(
        "stars: {} from {} ({} left out where two brighter ones share their place)",
        catalog.stars.len() - map.crowded,
        p.display(),
        map.crowded
    );
    Some(map)
}

/// Sky gradient textures from envir.cfg uploaded into the scene.
pub(crate) fn setup_sky(
    args: &Args,
    renderer: &Renderer,
    scene: &mut Scene,
    envir: Option<&omsi_content::Envir>,
    weather: Option<&omsi_content::weather::Weather>,
) {
    const STOCK: [&str; 3] = [
        "Texture\\himmel01.bmp",
        "Texture\\himmel04.bmp",
        "Texture\\himmel05.bmp",
    ];
    let names = envir
        .map(|e| e.sky_textures.clone())
        .unwrap_or_else(|| STOCK.map(String::from));
    let mut ids = Vec::new();
    for (n, stock) in names.iter().zip(STOCK) {
        let p = omsi_cfg::resolve_path(&args.root, n);
        // a sky pack's picture that cannot be read leaves the stock one in its place: giving
        // up here took the clouds with it, whatever the weather (#749)
        let img = omsi_texture::decode_file(&p).or_else(|e| {
            log::warn!("sky texture {}: {e}", p.display());
            omsi_texture::decode_file(&omsi_cfg::resolve_path(&args.root, stock))
        });
        match img {
            Ok(img) => ids.push(renderer.add_texture(scene, &img, false)),
            Err(e) => {
                log::warn!("sky texture {stock}: {e}");
                return;
            }
        }
    }
    // the weather's cloud type (Weather/clouds.cfg: Cumulus 1..3, Overcast 1; the storm's is
    // Overcast 1) with its own texture, whose alpha is the clouds' shape;
    // `Texture\clouds.tga` when there is none
    let kind = weather
        .and_then(|w| w.cloud_kind().texture_type(&w.clouds.0).map(str::to_string))
        .unwrap_or_default();
    let typed = cloud_texture(&args.root, &kind);
    // "DirectX9 (D3D9Ex)" draws the weather's cloud type itself, from its picture (nothing
    // else is made of it there: no cloud field)
    let picture = if crate::output::Backend::wanted() == crate::output::Backend::D3d9 {
        typed.as_ref().map(cloud_picture)
    } else {
        None
    };
    let picture = picture.map(|img| renderer.add_texture(scene, &img, true));
    renderer.set_sky_cloud_picture(scene, picture);
    let cover = typed.or_else(|| {
        omsi_texture::decode_file(&omsi_cfg::resolve_path(&args.root, "Texture\\clouds.tga")).ok()
    });
    let t = std::time::Instant::now();
    let field = cloud_field(cover.as_ref());
    log::debug!(
        "cloud field made in {:.0} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let clouds = Some(renderer.add_texture(scene, &field, true));
    // the sun's and the moon's pictures, which the classic sky draws where they stand (a
    // root without them has no sun or moon drawn there)
    let mut bodies = [None, None];
    for (slot, name) in bodies
        .iter_mut()
        .zip(["Texture\\sonne.bmp", "Texture\\mond.bmp"])
    {
        let p = omsi_cfg::resolve_path(&args.root, name);
        match omsi_texture::decode_file(&p) {
            Ok(img) => *slot = Some(renderer.add_texture(scene, &img, false)),
            Err(e) => log::warn!("sky texture {}: {e}", p.display()),
        }
    }
    renderer.set_sky_bodies(scene, bodies[0], bodies[1]);
    // the night's stars (helper\stars.dat), laid out once for the sky shaders
    if scene.sky_stars().is_none() {
        if let Some(map) = star_map(&args.root) {
            let image = omsi_texture::Image {
                width: map.width,
                height: map.height,
                rgba: map.rgba,
                has_alpha: true,
            };
            renderer.set_star_map(scene, Some((&image, map.cells)));
        }
    }
    // the sun's glare: a lamp's glow (Texture\licht.bmp) and star (Texture\light_effect1.bmp)
    renderer.set_sun_glare(
        scene,
        Some([
            crate::world::lights::glow_texture_id(),
            crate::world::lights::star_texture_id(),
        ]),
    );
    renderer.set_sky_textures_clouds(scene, [ids[0], ids[1], ids[2]], clouds);
}

/// Edge of the cloud field texture (texels); it tiles.
const FIELD: usize = 512;

/// The texture both sky shaders draw their clouds from, seamless in both directions:
/// R the weather's own cloud picture (Weather/clouds.cfg) - where its clouds are, the sky
/// has more; G the shape of the cumulus, fractal noise bent by more noise, equalised so
/// that a threshold of 1 - f covers exactly the fraction f of the sky; B billows for the
/// cauliflower edges; A how tall each cloud grows. Stored in sRGB bytes so that the
/// shader reads the values back as they were made.
pub(crate) fn cloud_field(cover: Option<&omsi_texture::Image>) -> omsi_texture::Image {
    let n = FIELD;
    let lattice = |x: i64, y: i64, period: i64, seed: u32| -> f32 {
        let (x, y) = (x.rem_euclid(period) as u32, y.rem_euclid(period) as u32);
        let mut h = x.wrapping_mul(0x8da6_b343)
            ^ y.wrapping_mul(0xd816_3841)
            ^ seed.wrapping_mul(0xcb1a_b31f);
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= h >> 15;
        (h & 0xffff) as f32 / 65535.0
    };
    // value noise with `period` cells across the tile, at a point of the tile (0..1)
    let noise = |u: f32, v: f32, period: i64, seed: u32| -> f32 {
        let (x, y) = (u * period as f32, v * period as f32);
        let (ix, iy) = (x.floor() as i64, y.floor() as i64);
        let (fx, fy) = (x - ix as f32, y - iy as f32);
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let a = lattice(ix, iy, period, seed)
            + (lattice(ix + 1, iy, period, seed) - lattice(ix, iy, period, seed)) * sx;
        let b = lattice(ix, iy + 1, period, seed)
            + (lattice(ix + 1, iy + 1, period, seed) - lattice(ix, iy + 1, period, seed)) * sx;
        a + (b - a) * sy
    };
    let fbm = |u: f32, v: f32, period: i64, octaves: u32, seed: u32| -> f32 {
        let (mut sum, mut amp, mut norm, mut p) = (0.0, 0.5, 0.0, period);
        for o in 0..octaves {
            sum += amp * noise(u, v, p, seed + o * 101);
            norm += amp;
            amp *= 0.5;
            p *= 2;
        }
        sum / norm
    };
    let mut shape = vec![0f32; n * n];
    let mut billow = vec![0f32; n * n];
    let mut tall = vec![0f32; n * n];
    // (rows in parallel: 512 x 512 texels of a few octaves each)
    use rayon::prelude::*;
    shape
        .par_chunks_mut(n)
        .zip(billow.par_chunks_mut(n))
        .zip(tall.par_chunks_mut(n))
        .enumerate()
        .for_each(|(y, ((s_row, b_row), t_row))| {
            let v = y as f32 / n as f32;
            for x in 0..n {
                let u = x as f32 / n as f32;
                // bend the cumulus field with a coarser one, so that clouds are not blobs on a grid
                let wu = fbm(u, v, 4, 3, 11) - 0.5;
                let wv = fbm(u, v, 4, 3, 23) - 0.5;
                s_row[x] = fbm(u + wu * 0.12, v + wv * 0.12, 6, 5, 37);
                let mut b = 0.0;
                let mut amp = 0.5;
                let mut p = 24;
                for o in 0..3 {
                    b += amp * (1.0 - (noise(u, v, p, 53 + o) * 2.0 - 1.0).abs());
                    amp *= 0.5;
                    p *= 2;
                }
                b_row[x] = b / 0.875;
                t_row[x] = fbm(u, v, 3, 2, 71);
            }
        });
    // equalise the shape: its rank, so that a threshold is a fraction of the sky
    let mut order: Vec<u32> = (0..(n * n) as u32).collect();
    order.par_sort_unstable_by(|a, b| shape[*a as usize].total_cmp(&shape[*b as usize]));
    let mut equal = vec![0f32; n * n];
    for (rank, &i) in order.iter().enumerate() {
        equal[i as usize] = rank as f32 / (n * n - 1) as f32;
    }
    let stretch = |v: &mut Vec<f32>| {
        let (lo, hi) = v
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        for x in v.iter_mut() {
            *x = (*x - lo) / (hi - lo).max(1e-6);
        }
    };
    stretch(&mut billow);
    stretch(&mut tall);
    let to_srgb = |x: f32| -> u8 {
        let x = x.clamp(0.0, 1.0);
        let s = omsi_texture::srgb::from_linear(x);
        (s * 255.0 + 0.5) as u8
    };
    // the weather's picture, sampled bilinearly (it tiles as well), its brightness the cover
    let weather = |u: f32, v: f32| -> f32 {
        let Some(img) = cover else { return 0.5 };
        let (w, h) = (img.width as i64, img.height as i64);
        let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
        let (ix, iy) = (x.floor() as i64, y.floor() as i64);
        let (fx, fy) = (x - ix as f32, y - iy as f32);
        let px = |xx: i64, yy: i64| {
            let i = ((yy.rem_euclid(h) * w + xx.rem_euclid(w)) * 4) as usize;
            (img.rgba[i] as f32 + img.rgba[i + 1] as f32 + img.rgba[i + 2] as f32) / (3.0 * 255.0)
        };
        let a = px(ix, iy) + (px(ix + 1, iy) - px(ix, iy)) * fx;
        let b = px(ix, iy + 1) + (px(ix + 1, iy + 1) - px(ix, iy + 1)) * fx;
        a + (b - a) * fy
    };
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let o = i * 4;
            rgba[o] = to_srgb(weather(x as f32 / n as f32, y as f32 / n as f32));
            rgba[o + 1] = to_srgb(equal[i]);
            rgba[o + 2] = to_srgb(billow[i]);
            // (alpha is not sRGB-coded)
            rgba[o + 3] = (tall[i].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
    omsi_texture::Image {
        width: n as u32,
        height: n as u32,
        rgba,
        has_alpha: true,
    }
}

/// The texture of a cloud type named in `Weather/clouds.cfg` (`[cloudtype]` name, texture,
/// size in metres, sct/ovc), as the sky shaders read it: the cover in the colour channels.
/// A scattered type's texture is white with the clouds in its alpha; an overcast one is a
/// picture of the cloud deck, its brightness is the cover.
fn cloud_texture(root: &Path, kind: &str) -> Option<omsi_texture::Image> {
    if kind.is_empty() || kind.starts_with("-1") {
        return None;
    }
    let clouds = omsi_content::Envir::load(&root.join("Weather").join("clouds.cfg")).ok()?;
    let file = clouds.cloud_type(kind)?.texture.trim().to_string();
    let mut img = omsi_texture::decode_file(&omsi_cfg::resolve_path(
        &omsi_cfg::resolve_path(&root, "Texture"),
        &file,
    ))
    .ok()?;
    if img.has_alpha {
        for px in img.rgba.chunks_mut(4) {
            let a = px[3];
            px[0] = a;
            px[1] = a;
            px[2] = a;
            px[3] = 255;
        }
        img.has_alpha = false;
    }
    log::info!("clouds: {kind} ({file})");
    Some(img)
}

/// A cloud type's picture as "DirectX9 (D3D9Ex)" draws it: white, the cover (what
/// [`cloud_texture`] made of its alpha or brightness) in the alpha channel.
fn cloud_picture(cover: &omsi_texture::Image) -> omsi_texture::Image {
    let mut img = cover.clone();
    for px in img.rgba.chunks_mut(4) {
        px[3] = px[0];
        px[0] = 255;
        px[1] = 255;
        px[2] = 255;
    }
    img.has_alpha = true;
    img
}

/// Cloud cover of a weather file (`[clouds]` type, see `CloudKind::cover`: Cumulus 1..3
/// scattered to broken, Overcast and the storm closed) - 0..1; the cover drifts with the
/// wind. Where Enhanced draws a storm's cells (the `storm_clouds` setting), the sky between
/// them is not the closed deck but `Cumulus 2`'s heaps (spec 006, FR-006): the cells take
/// the sun where they stand.
pub(crate) fn clouds_of(
    w: &omsi_content::weather::Weather,
    drift: [f64; 2],
    graphics: omsi_cfg::GraphicsMode,
) -> (f32, [f32; 2]) {
    let kind = w.cloud_kind();
    if kind == CloudKind::Clear || !CLOUDS.load(std::sync::atomic::Ordering::Relaxed) {
        return (0.0, [0.0; 2]);
    }
    let cover = if kind == CloudKind::Cumulonimbus && storm_drawn(graphics) {
        CloudKind::Cumulus(2).cover()
    } else {
        kind.cover()
    };
    (cover, [drift[0] as f32, drift[1] as f32])
}

/// Whether `graphics` draws a storm's cells: Enhanced, with the `storm_clouds` setting on.
pub fn storm_drawn(graphics: omsi_cfg::GraphicsMode) -> bool {
    graphics == omsi_cfg::GraphicsMode::Enhanced
        && STORM_CLOUDS.load(std::sync::atomic::Ordering::Relaxed)
}

/// The clouds' drift after `time` seconds of a steady wind (see `cloud_drift_step`).
pub fn cloud_drift_at(w: &omsi_content::weather::Weather, time: f64) -> [f64; 2] {
    let mut d = [0.0; 2];
    cloud_drift_step(&mut d, w, time);
    d
}

/// Move the clouds on by `secs` of [wind] direction (deg) speed (m/s), in units of 2500 m
/// (`Lighting::cloud_offset`), wrapped round after `clouds::DRIFT_PERIOD`, where every
/// pattern the clouds are drawn from repeats. (Taken from the absolute time, every change
/// of the wind while a weather blends in moved the whole sky by time x change. Kept in 64
/// bits: far from zero, a light wind's step a frame is below what 32 bits can add.)
pub fn cloud_drift_step(d: &mut [f64; 2], w: &omsi_content::weather::Weather, secs: f64) {
    let (dir, speed) = (w.wind.0.to_radians() as f64, w.wind.1 as f64);
    let wrap = omsi_render::clouds::DRIFT_PERIOD / 2500.0;
    let s = secs * speed / 2500.0;
    d[0] = (d[0] + dir.sin() * s).rem_euclid(wrap);
    d[1] = (d[1] + dir.cos() * s).rem_euclid(wrap);
}

/// What the renderer gets of the storm this frame (`Lighting::storm`): its cells within 60
/// km of the camera (world position, m), nearest first, their anvils leaning downwind;
/// whether `graphics` draws them (`storm_drawn`); the flash lit now, which lights the scene
/// in every mode (FR-014). `None` when the weather is no storm or the
/// clouds are off.
pub fn storm_light(
    storm: &Storm,
    w: &omsi_content::weather::Weather,
    time: f64,
    camera: [f64; 3],
    cloud_drift: [f64; 2],
    graphics: omsi_cfg::GraphicsMode,
) -> Option<omsi_render::StormLight> {
    if storm.cover == 0 || !CLOUDS.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let mut near = [NearCell::default(); MAX_CELLS];
    let ground = [camera[0], camera[1]];
    let n = storm.cells_near(time, ground, cloud_drift, NEAR, &mut near);
    let lean = downwind(w).map(|v| v as f32);
    let mut light = omsi_render::StormLight {
        count: n as u8,
        drawn: storm_drawn(graphics),
        flash: storm
            .flash_now(time, ground, cloud_drift)
            .map(|f| flash_light(&f, storm.base, camera[2])),
        ..Default::default()
    };
    for (out, c) in light.cells.iter_mut().zip(&near[..n]) {
        *out = omsi_render::StormCellLight {
            centre: [c.offset[0] as f32, c.offset[1] as f32],
            base_radius: c.cell.base_radius,
            top: c.cell.top,
            anvil_radius: c.cell.anvil_radius,
            lean,
            strength: c.strength,
        };
    }
    Some(light)
}

/// The peak luminous intensity (cd) of a bolt to the ground, and of a flash inside the cloud
/// as it comes out of it (the cloud spreads and dims it): a bolt 1 km off lights the street
/// with some 4000 lux, one 10 km off with 40.
const BOLT_CANDELA: f64 = 4.0e9;
const IN_CLOUD_CANDELA: f64 = 1.2e9;

/// What the renderer gets of a flash lit now, for a camera `camera_z` m above the map's height
/// zero under a cloud base `base` m high: where it is from the camera, and the light it throws
/// on it (`FlashLight`). A bolt's light comes from all its channel, from the ground up to the
/// base: it falls from the channel's middle (from its foot it would only graze the street).
fn flash_light(f: &LitFlash, base: f32, camera_z: f64) -> omsi_render::FlashLight {
    let point = [f.offset[0], f.offset[1], f.flash.height as f64 - camera_z];
    let d = (point[0] * point[0] + point[1] * point[1] + point[2] * point[2]).sqrt();
    let to_ground = f.flash.kind == FlashKind::ToGround;
    let (candela, from) = if to_ground {
        let middle = 0.5 * (f.flash.height + base) as f64 - camera_z;
        (BOLT_CANDELA, [point[0], point[1], middle])
    } else {
        (IN_CLOUD_CANDELA, point)
    };
    // (lux over 10 000: the renderer's units; never nearer than 300 m, inside the shaft)
    let irradiance = candela * f.level as f64 / d.max(300.0).powi(2) / 10_000.0;
    let length = (from[0] * from[0] + from[1] * from[1] + from[2] * from[2]).sqrt();
    let unit = |v: f64| (v / length.max(1.0)) as f32;
    omsi_render::FlashLight {
        dir: [unit(from[0]), unit(from[1]), unit(from[2])],
        irradiance: irradiance as f32,
        point: point.map(|v| v as f32),
        to_ground,
        seed: f.flash.seed,
    }
}

/// Where the wind blows to, a unit vector in world x and y (zero in no wind): the clouds
/// drift against the wind's "from", the anvils and the rain shafts lean that way.
pub fn downwind(w: &omsi_content::weather::Weather) -> [f64; 2] {
    if w.wind.1 < 0.5 {
        return [0.0; 2];
    }
    let dir = (w.wind.0 as f64).to_radians();
    [-dir.sin(), -dir.cos()]
}

/// Where the camera stands under a storm, for `precip_here`.
#[derive(Clone, Copy, Debug)]
pub struct StormHere<'a> {
    pub storm: &'a Storm,
    /// The storm's time (`storm::storm_time`).
    pub time: f64,
    /// The camera's world position (m, x and y).
    pub camera: [f64; 2],
    /// The clouds' drift (`cloud_drift_step`).
    pub drift: [f64; 2],
}

/// The precipitation where the camera is: its kind (0 none, 1 rain, 2 snow) and rate (0..1).
/// Under a storm (`Cumulonimbus`) it falls only from the cells' rain shafts (FR-017,
/// `Storm::precip_share`); every other weather keeps it map-wide (FR-019), as does a storm
/// where nobody stands under it (`here` None: a session not begun, a picture, the AI).
/// Every reader of the precipitation takes it from here (FR-018, FR-020).
pub fn precip_here(w: &omsi_content::weather::Weather, here: Option<StormHere>) -> (i32, f32) {
    let (kind, rate) = precip_of(w);
    match here {
        Some(h) if w.cloud_kind() == CloudKind::Cumulonimbus => {
            // (out of every shaft nothing falls, of no kind: a kind at no rate still drew a
            // light rain, and the vehicle scripts read it as rain on their windows)
            let rate = rate * h.storm.precip_share(h.time, h.camera, h.drift, downwind(w));
            if rate > 0.0 {
                (kind, rate)
            } else {
                (0, 0.0)
            }
        }
        _ => (kind, rate),
    }
}

/// How wet the roads are: rain soaks them in a few minutes, sunshine dries them in about
/// twenty. `secs` is how long this weather has been running.
pub(crate) fn road_wetness(rate: f32, secs: f64, start: f32) -> f32 {
    if rate > 0.0 {
        (start + secs as f32 * rate / 180.0).clamp(0.0, 1.0)
    } else {
        (start - secs as f32 / 1200.0).clamp(0.0, 1.0)
    }
}

/// The renderer's lighting for this weather at this moment: the daylight, then what the
/// cloud cover, the rain and the snow make of it.
pub fn weather_lighting(
    daylight: &omsi_sim::Daylight,
    w: &omsi_content::weather::Weather,
    precip: (i32, f32),
    cloud_drift: [f64; 2],
    wetness: f32,
    shadows: bool,
    graphics: omsi_cfg::GraphicsMode,
) -> omsi_render::Lighting {
    let mut lighting = lights::lighting_from(daylight, w.fog.0);
    // (Vanilla's Direct3D 9Ex renderer takes the plain path's plan)
    lighting.path = if graphics == omsi_cfg::GraphicsMode::Enhanced {
        omsi_render::ShadingPath::Hdr
    } else {
        omsi_render::ShadingPath::Linear
    };
    let (density, offset) = clouds_of(w, cloud_drift, graphics);
    lighting.cloud_density = density;
    lighting.cloud_offset = offset;
    lighting.cloud_height = w.clouds.1;
    let model_sky = *crate::weather::weather_model::CURRENT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (kind, rate) = precip;
    lights::apply_weather(
        &mut lighting,
        density,
        kind,
        rate,
        if w.snow { 1.0 } else { 0.0 },
    );
    lighting.roads_clear = w.snow && !w.snow_on_road;
    if let Some(custom) = CustomWeather::parse(&w.path.to_string_lossy()) {
        let k = custom.brightness;
        lighting.sun_intensity *= k;
        // (Enhanced: the automatic exposure takes the picture back up to the eye's level
        // whatever the weather's brightness, so there it only takes the sun away. The
        // mirrors, drawn with the plain shading and graded by no exposure, went dark with
        // the light instead - black at 0 % beside a window still in daylight, #1018.)
        if !lighting.hdr() {
            lighting.secondary *= k;
            lighting.ambient *= k;
            lighting.sky_color *= k;
            lighting.fog_color *= k;
        }
    }
    lighting.wetness = wetness;
    // [wind] direction (deg) and speed (m/s): the snowfall drifts with it
    lighting.wind = glam::Vec3::new(
        w.wind.0.to_radians().sin() * w.wind.1,
        w.wind.0.to_radians().cos() * w.wind.1,
        0.0,
    );
    omsi_sim::particles::set_wind(lighting.wind);
    // OMSI hides the sun under an 'ovc' cloud type (the Overcast ones in clouds.cfg) and
    // draws no sun shadows below 350 m visibility
    let overcast = w.cloud_kind().is_overcast();
    // (Enhanced: an overcast sky is shaded through the clouds' shade map, so it keeps its
    // shadows; only the thick weather fog takes them)
    lighting.shadows = shadows && (lighting.hdr() || !overcast) && w.fog.0 > 350.0;
    // (a street lamp casts its shadow in any weather)
    lighting.lamp_shadows = shadows;
    // the physical model: how much of which cloud there is and what the air holds, which
    // the enhanced atmosphere turns into light (the `.owt` values above stay for the rest)
    if let Some(m) = model_sky.filter(|_| lighting.hdr()) {
        if CLOUDS.load(std::sync::atomic::Ordering::Relaxed) {
            lighting.cloud_density = m.cumulus.max(m.deck * 0.95);
        }
        lighting.overcast = m.deck;
        lighting.veil = m.veil;
        lighting.air = Some([m.haze, m.angstrom, m.aerosol_height]);
    }
    lighting
}

/// The weather's own precipitation, map-wide: read only through `precip_here`.
fn precip_of(w: &omsi_content::weather::Weather) -> (i32, f32) {
    let kind = w.precip.first().copied().unwrap_or(0.0) as i32;
    let rate = if kind == 0 {
        0.0
    } else {
        (w.precip.get(1).copied().unwrap_or(0.0) / 255.0).clamp(0.0, 1.0)
    };
    (kind, rate)
}

/// Push the weather into a vehicle's script host, with the precipitation where the camera
/// is (`precip_here`).
pub(crate) fn apply_weather(
    v: &mut omsi_sim::VehicleInstance,
    w: &omsi_content::weather::Weather,
    precip: (i32, f32),
    wetness: f32,
) {
    let (kind, rate) = precip;
    v.host.precip_type = kind as f32;
    v.host.precip_rate = rate;
    v.host.street_cond = street_condition(w, precip, wetness);
    v.set_var("PrecipType", kind as f32);
    v.set_var("PrecipRate", rate);
    v.host.temperature = w.temp.0;
    v.host.abs_humidity = w.temp.1;
    omsi_sim::host::set_ambient_weather(w.temp.0, w.temp.1);
}

/// `OMSI_DEBUG_SOUND[=seconds]`: how often the mixer says what every sound entry of the
/// player's bus is doing, and what the environment sounds play (5 s by default).
pub(crate) fn debug_sound_every() -> Option<f32> {
    static EVERY: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        omsi_cfg::flags::DEBUG_SOUND
            .text()
            .map(|v| v.parse::<f32>().ok().filter(|s| *s > 0.0).unwrap_or(5.0))
    })
}

/// The road under the wheels as the scripts and the sound configurations read it
/// (`StreetCond`): 0 dry, 1 wet, 2 covered in snow. A snowfall (or a weather with
/// `[snowOnRoad]`) puts it into the upper half, everything else follows the water film.
pub(crate) fn street_condition(
    w: &omsi_content::weather::Weather,
    precip: (i32, f32),
    wetness: f32,
) -> f32 {
    let wet = wetness.clamp(0.0, 1.0);
    if w.snow_on_road || precip.0 == 2 {
        1.0 + wet
    } else {
        wet
    }
}

/// How wet the roads are when a session starts: what this weather has already left on them
/// (`[groundwet]`, 0 … 255), and at least what the rain falling now (`precip`) would soak
/// them to.
pub(crate) fn initial_wetness(w: &omsi_content::weather::Weather, precip: (i32, f32)) -> f32 {
    let rate = precip.1;
    let falling = if rate > 0.0 {
        (0.4 + rate).min(1.0)
    } else {
        0.0
    };
    (w.ground_wet[0] / 255.0).clamp(0.0, 1.0).max(falling)
}

pub(crate) use omsi_launcher_lib::weather::metar_airports;

/// The weather of an airport's METAR report (aviationweather.gov), or a clear day when it
/// cannot be had (no network, an unknown station).
pub(crate) fn fetch_metar(icao: &str) -> omsi_content::weather::Weather {
    // A station reports about twice an hour: the same station asked again within a few
    // minutes (the season of the textures, then the session's weather) gets the report it
    // already has rather than a second download that holds up the start.
    static LAST: std::sync::Mutex<
        Option<(String, std::time::Instant, omsi_content::weather::Weather)>,
    > = std::sync::Mutex::new(None);
    const FRESH: std::time::Duration = std::time::Duration::from_secs(600);
    let key = icao.trim().to_ascii_uppercase();
    if let Some((k, at, w)) = LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if *k == key && at.elapsed() < FRESH {
            return w.clone();
        }
    }
    let w = match try_metar(icao) {
        Some(w) => w,
        None => {
            log::warn!(
                "current weather at {icao}: no METAR report could be had; a clear day instead"
            );
            return omsi_content::weather::from_metar(icao, "CAVOK");
        }
    };
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((key, std::time::Instant::now(), w.clone()));
    w
}

/// The request for a station's METAR report. The code comes from a setting, a server or a
/// file, so it must not be able to add a parameter or change the path (`EDDB&format=json`,
/// `../x`, `#`): it has to look like a station code (2 to 8 letters or digits) and is
/// percent-encoded anyway. The host is fixed; nothing else of the URL is variable.
pub fn metar_url(icao: &str) -> Option<String> {
    let code = icao.trim();
    if !(2..=8).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!(
        "https://aviationweather.gov/api/data/metar?ids={}&format=raw",
        percent_encode(&code.to_ascii_uppercase())
    ))
}

/// `text` with everything but unreserved characters (`A-Z a-z 0-9 - . _ ~`) as `%XX`.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The weather of an airport's METAR report, None when it cannot be had.
pub(crate) fn try_metar(icao: &str) -> Option<omsi_content::weather::Weather> {
    // (Tegel, OMSI's Berlin default, closed in 2020: Berlin's airport now reports)
    let icao = match icao.to_ascii_uppercase().as_str() {
        "EDDT" | "EDDI" | "" => "EDDB".to_string(),
        other => other.to_string(),
    };
    let Some(url) = metar_url(&icao) else {
        log::warn!("current weather: {icao:?} is not a station code, no request made");
        return None;
    };
    let text = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(6))
        .call()
        .ok()
        .and_then(|r| r.into_string().ok())
        .map(|t| t.lines().next().unwrap_or("").trim().to_string())
        .filter(|t| !t.is_empty());
    let t = text?;
    log::info!("current weather at {icao}: {t}");
    let mut w = omsi_content::weather::from_metar(&icao, &t);
    w.path = std::path::PathBuf::from(format!("metar:{icao}"));
    Some(w)
}

/// The start of a weather text that carries a METAR report's values (not a file, not a
/// download): what a host or server with the METAR sync tells the players, who make the
/// weather from it themselves and need no sync of their own.
pub(crate) const REPORT: &str = "metar-report:";

/// `w` (made from a METAR report) as the text the session tells the players: the station and
/// the report up to its forecast, which `from_metar` does not read either.
pub(crate) fn report_wire(w: &omsi_content::weather::Weather) -> Option<String> {
    let path = w.path.to_string_lossy();
    let icao = path.strip_prefix("metar:")?;
    let mut raw: Vec<&str> = Vec::new();
    for t in w.description.split_whitespace() {
        if matches!(
            t.trim_end_matches('='),
            "TEMPO" | "BECMG" | "NOSIG" | "RMK" | "PROB30" | "PROB40"
        ) {
            break;
        }
        raw.push(t);
    }
    let raw = raw.join(" ");
    if icao.is_empty() || raw.is_empty() {
        return None;
    }
    // (the network's weather field holds 260 characters)
    Some(format!("{REPORT}{icao} {raw}").chars().take(250).collect())
}

/// The weather of a text made by `report_wire`.
pub(crate) fn from_report(s: &str) -> Option<omsi_content::weather::Weather> {
    let (icao, raw) = s.trim().strip_prefix(REPORT)?.split_once(' ')?;
    if !(3..=5).contains(&icao.len()) || !icao.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let mut w = omsi_content::weather::from_metar(icao, raw);
    w.path = std::path::PathBuf::from(format!("metar:{icao}"));
    Some(w)
}
