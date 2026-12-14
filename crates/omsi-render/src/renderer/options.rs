//! The renderer's options and the scaled scene: `RenderOptions`, the picture's format and
//! the dynamic resolution.

use super::state::SHADOW_SIZE;
use crate::gpu::MSAA;
use crate::lighting::ShadingPath;

/// What the renderer is built with: the user's graphics settings.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// Samples per pixel: 1 (off), 2, 4 or 8.
    pub msaa: u32,
    /// Anisotropic filtering: 1 (off) .. 16.
    pub anisotropy: u16,
    /// Sun shadow map size per cascade (1024, 2048, 4096).
    pub shadow_size: u32,
    /// Screen-space ambient occlusion.
    pub ssao: bool,
    /// The 3D picture of the window drawn at this fraction of its size and scaled up
    /// (0.5..1); 0 = automatic: full size up to `AUTO_SCALE_PIXELS`, smaller above.
    pub render_scale: f32,
    /// Uncompressed texture files (BMP, TGA, JPG) are compressed to BC1/BC3 on loading
    /// where the device takes block formats and the result is close to the picture
    /// (DXT files always go up as blocks there).
    pub compress_textures: bool,
    /// FXAA over the enhanced path's tone-mapped picture.
    pub fxaa: bool,
    /// The original's `performance_minObjSize` (see `Lighting::min_obj_size`, which may
    /// raise it for one picture, as the mirrors do).
    pub min_obj_size: f32,
    /// The original's `performance_maxObjDist` (m): objects farther away are not drawn
    /// unless they say `[noDistanceCheck]`. 0 = no limit.
    pub max_obj_dist: f32,
    /// Only the meshes the models mark `[shadow]` cast sun shadows, as in OMSI 2 (else every
    /// solid mesh does).
    pub omsi_shadow_casters: bool,
    /// Draw the models' `[isshadow]` shadow meshes - OMSI's flat blob under a vehicle,
    /// standing in for the sky light the body keeps off the road (see [`Instance::blob`]).
    /// Off, the sun shadow map is all the shading under a vehicle, and the blob (which
    /// OMSI draws whatever the depth) cannot be seen at all.
    pub shadow_blobs: bool,
    /// The materials' reflection maps (`[matl_envmap]`: the shine of paint, chrome and
    /// glass). Off, nothing mirrors the sky photo - some players find it too strong.
    pub reflections: bool,
    /// The graphics path to build: only that mode's pipelines, look-up tables and probe are
    /// created (spec 001, FR-026). Enhanced on a device that cannot take it (OpenGL's
    /// texture units) is built as Vanilla+, with a warning.
    pub path: ShadingPath,
    /// The smoke systems show in the mirrors' pictures (OMSI's option "no smoke in
    /// reflections", off).
    pub smoke_in_mirrors: bool,
    /// The sun's (and at night the moon's) shadow maps are drawn when the light allows it.
    pub sun_shadows: bool,
    /// Enhanced's sky occlusion map (`passes::sky_map`) is drawn and read, with the sun
    /// shadows on. Off, the ambient occlusion is the screen's alone and the map costs nothing.
    pub sky_map: bool,
    /// The light coronas round the lamps, the smoke and the falling snow are drawn.
    pub coronas: bool,
    pub smoke: bool,
    pub snowfall: bool,
    /// The rain's picture on the glass (what is behind the panes drawn first).
    pub glass_picture: bool,
    /// The wet roads reflect the scene (`reflections` must be on as well).
    pub puddle_reflections: bool,
    /// The mirrors are drawn by the Enhanced path as the window is, not with the base
    /// shading.
    pub mirror_enhanced: bool,
    /// The passes can be timed when the game asks (`Renderer::set_pass_timing`, developer
    /// mode's Perf page): the device is opened with timestamp queries where the adapter has
    /// them, and no pass is timed until timing is switched on. OMSI_GPU_TIMERS times every
    /// pass from the start whatever this says.
    pub pass_timers: bool,
    /// The game build drawing (its commit and date): a reduced renderer remembered for the
    /// adapter (`gpu::fallback_load`) is taken only with the build it was found with.
    pub build: &'static str,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            msaa: MSAA,
            anisotropy: 8,
            shadow_size: SHADOW_SIZE,
            ssao: true,
            render_scale: 0.0,
            compress_textures: true,
            fxaa: true,
            min_obj_size: 0.013,
            max_obj_dist: 0.0,
            omsi_shadow_casters: false,
            shadow_blobs: true,
            reflections: true,
            path: ShadingPath::Hdr,
            smoke_in_mirrors: true,
            sun_shadows: true,
            sky_map: true,
            coronas: true,
            smoke: true,
            snowfall: true,
            glass_picture: true,
            puddle_reflections: true,
            mirror_enhanced: false,
            pass_timers: false,
            build: "",
        }
    }
}

/// Automatic render scale: a window of up to this many pixels is drawn at full size (the
/// default 1600x900 window and a 2560x1080 screen are); a bigger one - a Retina window has
/// four times the pixels of its size in points - gets a 3D picture of about this many
/// pixels, scaled up. The HUD is always drawn at full size. Elsewhere (a desktop card on a
/// 1440p or 4K screen) the picture is drawn at full size up to 4K: scaled down to 2.8
/// million pixels, a 4K screen showed a picture of 58 % its size, and the enhanced
/// graphics looked like textures of low quality; the frame-rate governor still steps down
/// on a card that cannot keep up.
pub const AUTO_SCALE_PIXELS: f32 = if cfg!(target_os = "macos") || cfg!(target_os = "android") {
    2_800_000.0
} else {
    8_400_000.0
};

/// The render scale for a picture of this size: the requested one (0.5..1), or with 0
/// (automatic) full size up to `AUTO_SCALE_PIXELS` and that many pixels above it.
/// A requested one keeps to the same budget on a Mac or a phone: the Low preset's fixed
/// 0.75 of a Retina window drew more pixels than the budget allows (3.24 of 2.8 million
/// on a 3200x1800 window), and the automatic scale would never have drawn that many.
pub fn scene_scale_for(requested: f32, width: u32, height: u32) -> f32 {
    let pixels = width as f32 * height as f32;
    if requested > 0.0 {
        let requested = requested.clamp(0.5, 1.0);
        if (cfg!(target_os = "macos") || cfg!(target_os = "android")) && pixels > AUTO_SCALE_PIXELS
        {
            return requested.min((AUTO_SCALE_PIXELS / pixels).sqrt().clamp(0.5, 1.0));
        }
        return requested;
    }
    if pixels <= AUTO_SCALE_PIXELS {
        1.0
    } else {
        (AUTO_SCALE_PIXELS / pixels).sqrt().clamp(0.5, 1.0)
    }
}
