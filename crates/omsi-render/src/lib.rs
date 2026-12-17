//! wgpu renderer.

mod api;
mod assets;
mod effects;
mod gpu;
mod interface;
mod lighting;
mod modes;
mod output;
mod passes;
mod renderer;
mod scene;
mod shaders;
mod sky;
mod targets;
// The public API, item by item: what the game (`omsi-app`) and the tests may use. Everything
// public comes through `api`; see ARCHITECTURE.md.
pub use api::{
    atmosphere, bake_vehicle_sky, catch, catching, clouds, fit_texture, gl_backend, note_adapter,
    panel_width, poll_gpu, prepare_mesh, prepare_meshes, prepare_texture, storm_visibility,
    volume_from_bytes, volume_to_bytes, wait_gpu, winit_window, AlphaMode, AssetMirror, BakeError,
    BlockingSet, BlockingSlot, BounceModel, Camera, Corona, CouplingFace, FlashLight, FramePlan,
    GpuMesh, GpuTexture, GpuWaitError, Instance, LightMode, Lighting, Material, MaterialDesc,
    MaterialExtra, MaterialId, MeshId, MirrorEvent, MirrorTexture, OverlayHook, PassTotal, PbrMaps,
    PlanBatch, PlanKind, PlanSink, PointLight, PreparedMesh, PreparedTexture, RenderOptions,
    RenderPhase, Renderer, Scene, ScreenView, ShadingPath, ShadowCaster, SkyImage, SkyVolume,
    SlotClass, SmokeParticle, StormCellLight, StormLight, SurfaceState, TexAddressing, TextureId,
    TripleScreen, Vertex, VolumeFileError, ADAPTER_TEXTURE_MB, ADAPTER_VRAM_MB, AUTO_SCALE_PIXELS,
    BAKE_VERSION, DEPTH_FORMAT, LAMP_CODE_STRIDE, LM_ATLAS_TILES, LM_TILE_PX, MAX_LAMPS_PER_MESH,
    MSAA, SHADOW_RANGE, SHADOW_RANGE_CLOSE, SHADOW_RANGE_FAR, SHADOW_SIZE, STORM_HAZE_FROM,
    STORM_REACH, STORM_SHAFT_EDGE, STORM_SHAFT_LEAN, STORM_SHAFT_RADIUS, SUN_GLARE_BRIGHTNESS,
    SUN_GLARE_DISTANCE, SUN_GLARE_SIZE, VEHICLE_SKY_CANDIDATES, VEHICLE_SKY_PARTS,
};

#[cfg(feature = "test-support")]
pub mod testing;
