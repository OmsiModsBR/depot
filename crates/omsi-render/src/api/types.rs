//! The public types, constants and free functions, re-exported from the domains that own
//! them.

pub use crate::assets::{
    fit_texture, prepare_mesh, prepare_meshes, prepare_texture, AlphaMode, GpuMesh, GpuTexture,
    Material, MaterialDesc, MaterialExtra, PbrMaps, PreparedMesh, PreparedTexture, TexAddressing,
};
pub use crate::gpu::{
    catch, catching, gl_backend, note_adapter, poll_gpu, wait_gpu, GpuWaitError,
    ADAPTER_TEXTURE_MB, ADAPTER_VRAM_MB, DEPTH_FORMAT, MSAA,
};
pub use crate::interface::{FramePlan, PlanBatch, PlanKind, PlanSink};
pub use crate::lighting::vehicle_sky::{
    bake as bake_vehicle_sky, volume_from_bytes, volume_to_bytes, BakeError, BlockingSet,
    BlockingSlot, BounceModel, CouplingFace, FileError as VolumeFileError, SkyImage, SkyVolume,
    SlotClass, BAKE_VERSION, MAX_CANDIDATES as VEHICLE_SKY_CANDIDATES,
    MAX_PARTS as VEHICLE_SKY_PARTS,
};
pub use crate::lighting::{
    storm_visibility, Corona, FlashLight, LightMode, Lighting, PointLight, ShadingPath,
    SmokeParticle, StormCellLight, StormLight, LM_ATLAS_TILES, LM_TILE_PX, STORM_HAZE_FROM,
    STORM_REACH, STORM_SHAFT_EDGE, STORM_SHAFT_LEAN, STORM_SHAFT_RADIUS, SUN_GLARE_BRIGHTNESS,
    SUN_GLARE_DISTANCE, SUN_GLARE_SIZE,
};
pub use crate::output::{winit_window, PassTotal, SurfaceState};
pub use crate::passes::{SHADOW_RANGE, SHADOW_RANGE_CLOSE, SHADOW_RANGE_FAR};
pub use crate::renderer::lists::ShadowCaster;
pub use crate::renderer::{
    AssetMirror, MirrorEvent, MirrorTexture, OverlayHook, RenderOptions, Renderer,
    AUTO_SCALE_PIXELS, LAMP_CODE_STRIDE, MAX_LAMPS_PER_MESH, SHADOW_SIZE,
};
pub use crate::scene::{
    panel_width, Camera, Instance, MaterialId, MeshId, RenderPhase, Scene, ScreenView, TextureId,
    TripleScreen, Vertex,
};
pub use crate::sky::{atmosphere, clouds};
