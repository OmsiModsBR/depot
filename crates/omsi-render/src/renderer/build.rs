//! Making everything the renderer draws with, once at start (`Renderer::build`): the
//! shaders and layouts, then each pass's pipelines through its own builder.

use super::options::RenderOptions;
use super::state::Renderer;
use crate::assets::{AssetStore, TexAddressing};
use crate::effects::puddles;
use crate::gpu::{
    basic_pipelines, fault_is, sixteen_texture_units, target_2d, FaultHook, GpuContext, Samplers,
    GL_BACKEND,
};
use crate::interface::{ModeResources, RenderMode};
use crate::lighting::{LightMapAtlas, ShadingPath};
use crate::modes::{
    enhanced::{Enhanced, EnhancedResources},
    vanilla_plus::{self, VanillaPlus},
};
use crate::output::{Diagnostics, Presenter};
use crate::passes::{
    ao_pipelines, post_pipelines, prepass_pipelines, snow_layout, CoronaBuilder, Exposure,
    PathBuilders, SceneBuilder, ShadowResources, SkyBuilder, SnowBuilder, SpriteResources,
};
use crate::scene::{CameraUniform, CullHistory, Layouts};
use crate::shaders::scene_shader_source;
use crate::sky::{EnhancedUniform, SkyResources};
use crate::targets::TargetCache;

/// The render mode of a graphics path: the one function that names the modes. They keep no
/// state of their own yet, so they are shared, and the path may change from frame to frame.
pub fn mode_for(path: ShadingPath) -> &'static dyn RenderMode {
    match path {
        ShadingPath::Hdr => &Enhanced,
        ShadingPath::Linear => &VanillaPlus,
    }
}

/// The scene module of a graphics path: the core's shader with the path's own fragment shader
/// (Vanilla+ draws with the core's alone).
pub fn scene_shader_for(path: ShadingPath, gl: bool) -> String {
    scene_shader_source(gl, &scene_own_text(path))
}

/// The sky fragment shaders a path adds to the core's sky module.
pub fn sky_own_text(path: ShadingPath) -> &'static str {
    match path {
        ShadingPath::Hdr => crate::modes::enhanced::sky_text(),
        ShadingPath::Linear => "",
    }
}

/// The corona and smoke fragment shaders a path adds to the core's corona module.
pub fn corona_own_text(path: ShadingPath) -> String {
    match path {
        ShadingPath::Hdr => crate::modes::enhanced::corona_text(),
        ShadingPath::Linear => String::new(),
    }
}

/// The snowfall fragment shader a path adds to the core's snow module.
pub fn snow_own_text(path: ShadingPath) -> &'static str {
    match path {
        ShadingPath::Hdr => crate::modes::enhanced::snow_text(),
        ShadingPath::Linear => "",
    }
}

/// The fragment shaders a path adds to the core's scene module: the chosen mode's alone.
pub fn scene_own_text(path: ShadingPath) -> String {
    match path {
        ShadingPath::Hdr => crate::modes::enhanced::scene_text(),
        ShadingPath::Linear => vanilla_plus::scene_text().to_string(),
    }
}

impl Renderer {
    /// The pipelines, samplers and fixed textures of a renderer whose options are settled.
    pub fn build(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_name: String,
        format: wgpu::TextureFormat,
        options: RenderOptions,
    ) -> Renderer {
        let (msaa, shadow_size) = (options.msaa, options.shadow_size);
        let gpu = GpuContext::open(&device, format, msaa);
        if fault_is(FaultHook::Build) && msaa > 1 {
            // test hook for the fallback in `new_with`: a sample count no device takes
            let _ = target_2d(
                &device,
                "invalid",
                wgpu::Extent3d {
                    width: 4,
                    height: 4,
                    depth_or_array_layers: 1,
                },
                3,
                format,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            );
        }
        // the mode to build: Enhanced's textures do not fit OpenGL's units here, see
        // `sixteen_texture_units`
        let path = if options.path == ShadingPath::Hdr && sixteen_texture_units() {
            log::warn!("renderer: the enhanced graphics take more textures than OpenGL has units for on {adapter_name}; drawing vanilla+");
            ShadingPath::Linear
        } else {
            options.path
        };
        // One module for both paths: the enhanced fragment shader shares the vertex shader,
        // which the depth prepass relies on to the last bit (see `VsOut::clip`). Where the
        // enhanced mode is left out, the module has the core's shader alone.
        log::info!("renderer: compiling the scene shaders");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("omsi"),
            source: wgpu::ShaderSource::Wgsl(
                scene_shader_for(path, GL_BACKEND.load(std::sync::atomic::Ordering::Relaxed))
                    .into(),
            ),
        });
        let layouts = Layouts::new(&device);
        let light_map = LightMapAtlas::new(&device);
        let snow_layout = snow_layout(&device);
        let sprites = SpriteResources::new(&device, &queue, &snow_layout);
        let scene_builder = SceneBuilder::new(&device, &shader, &layouts);
        let vertex_layout = scene_builder.vertex_layout().clone();
        let shadows = ShadowResources::new(
            &device,
            shadow_size,
            &shader,
            &layouts.material_layout,
            &vertex_layout,
        );
        let hdr_format = wgpu::TextureFormat::Rgba16Float;
        let samplers = Samplers::new(&device, options.anisotropy);
        let camera_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let assets = AssetStore::new(&device, &queue);
        let builders = PathBuilders {
            scene: scene_builder,
            corona: CoronaBuilder::new(
                &device,
                &layouts,
                &sprites.corona_layout,
                msaa,
                &corona_own_text(path),
            ),
            snow: SnowBuilder::new(&device, &layouts, &snow_layout, msaa, snow_own_text(path)),
            sky: SkyBuilder::new(&device, &layouts, msaa, sky_own_text(path)),
            msaa,
            basic: basic_pipelines(),
        };
        let pass = vanilla_plus::plain_pass(&builders, format);
        let gl = GL_BACKEND.load(std::sync::atomic::Ordering::Relaxed);
        // what only the enhanced mode draws with is its own
        let own_mode: Option<Box<dyn ModeResources>> = (path == ShadingPath::Hdr).then(|| {
            Box::new(EnhancedResources::build(
                &builders,
                &device,
                &layouts.camera_layout,
                format,
                hdr_format,
                gl,
            )) as Box<dyn ModeResources>
        });
        let reflection_pass = (path == ShadingPath::Linear && !gl)
            .then(|| vanilla_plus::reflection_pass(&builders, hdr_format));
        let sky_shader = &builders.sky.module;
        let presenter = Presenter::new(&device, format, msaa);
        let gl = GL_BACKEND.load(std::sync::atomic::Ordering::Relaxed);
        // (Enhanced's own: GTAO reaching up to 4 m and the sky occlusion map, spec 009 US3)
        let ssao = ao_pipelines(
            &device,
            gl,
            (path == ShadingPath::Hdr).then(|| crate::passes::Gtao {
                text: crate::modes::enhanced::gtao_text(),
                radius: GTAO_RADIUS,
                sky_map: crate::passes::SkyMapParts {
                    shader: &shader,
                    shadow_layout: &shadows.shadow_layout,
                    material_layout: &layouts.material_layout,
                    vertex_layout: &vertex_layout,
                },
            }),
        );
        let prepass = prepass_pipelines(
            &device,
            &layouts.camera_layout,
            &layouts.material_layout,
            msaa,
            &shader,
            &vertex_layout,
        );
        let post = post_pipelines(&device, format, hdr_format);
        let adaptation = Exposure::new(&device, &post, &assets.white_texture, hdr_format);
        // --- enhanced lighting: the uniform, the sky table, the reflection probe
        let enh_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("enhanced lighting"),
            size: std::mem::size_of::<EnhancedUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky = SkyResources::new(
            &device,
            &queue,
            &layouts.sky_layout,
            sky_shader,
            &camera_buf,
            &enh_buf,
            &samplers.lin_sampler,
            hdr_format,
        );
        let diagnostics = Diagnostics::new(&device);
        // GLES cannot reliably read the depth buffer (the same limitation as SSAO).
        let puddles = (!gl).then(|| {
            puddles::Pipelines::new(
                &device,
                &shader,
                &layouts.camera_layout,
                &layouts.material_layout,
            )
        });
        Renderer {
            gpu,
            presenter,
            culling: CullHistory::new(),
            targets: TargetCache::new(),
            dynamic_scale: std::cell::Cell::new(1.0),
            shadows,
            assets,
            samplers,
            address_next: std::cell::Cell::new(TexAddressing::Wrap),
            light_map_next: std::cell::Cell::new(false),
            light_map,
            puddles,
            post,
            adaptation,
            diagnostics,
            enh_buf,
            sky,
            texture_aspect: None,
            rain_reflection: None,
            last_frame: None,
            instant_exposure: false,
            hold_exposure: false,
            // (OMSI_RENDER_CLOCK=<s>: the animations' clock starts that far on - offscreen
            // stills of moving things, the windy trees, at different moments)
            started: std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs_f64(
                    crate::gpu::debug()
                        .render_clock
                        .as_deref()
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .filter(|s| s.is_finite() && *s >= 0.0)
                        .unwrap_or(0.0),
                ))
                .unwrap_or_else(std::time::Instant::now),
            tree_gust_drift: std::cell::Cell::new((glam::DVec2::ZERO, 0.0)),
            ssao,
            layouts,
            prepass,
            device,
            queue,
            adapter_name,
            pass,
            own_mode,
            reflection_pass,
            sprites,
            camera_buf,
            shadow_blobs: options.shadow_blobs,
            options,
            env_heading: Default::default(),
            blend_by_origin: false,
            stats: Default::default(),
            overlay_hook: None,
            asset_mirror: Default::default(),
            plan_sink: None,
            counts: Default::default(),
            scratch: Default::default(),
        }
    }
}

/// Enhanced's ambient occlusion reach (m), the same at any distance from the camera. The depth
/// picture shows only the front of things, so whatever stands within the reach in front of a
/// surface counts as a solid block: at 4 m a post three metres before a wall laid a dark band
/// round its silhouette on the wall that moved with the camera. What lies further off, a
/// shelter's roof over the pavement, is the sky occlusion map's (spec 009, R-11, R-13).
const GTAO_RADIUS: f32 = 2.0;
