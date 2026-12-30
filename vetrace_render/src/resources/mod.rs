mod assets;
mod camera;
#[cfg(feature = "render_2d")]
mod camera_2d;
mod cubemap;
#[cfg(feature = "environment_import")]
mod cubemap_import;
mod environment;
mod free_flight_camera;
mod baked_lighting;
mod egui;
mod post_process;
mod reflection_control;
mod settings;
mod stats;
mod texture_compression;

pub use assets::{MeshAsset, MeshVertex, RenderAssets, TextureAsset};
pub use camera::Camera;
#[cfg(feature = "wgpu_render")]
pub(crate) use texture_compression::downsample_rgba8;
#[cfg(feature = "render_2d")]
pub use camera_2d::Camera2D;
pub use cubemap::CubemapAsset;
pub use environment::{EnvironmentCubemap, SkySun, DEFAULT_SUN_DIRECTION};
pub use free_flight_camera::FreeFlightCameraController;
pub use baked_lighting::{BakedLightingDebugMode, BakedLightingRuntimeMode, BakedLightingScene, BakedLightmapRegion, BakedProbeGrid, BakedProbeSample, BAKED_LIGHTING_FILE_VERSION};
pub(crate) use baked_lighting::{BakedLightingFile, BakedLightmapAtlas};
pub use egui::{
    EguiOverlayInputSnapshot, EguiOverlayKeyEvent, EguiOverlayKeyboardInputSnapshot,
    EguiOverlayPanel,
};
#[cfg(feature = "egui_render")]
pub use egui::{EguiTool, EguiToolContext, EguiToolLayer, EguiToolRegistry};
pub use reflection_control::ReflectionProbeCaptureRequests;
pub(crate) use reflection_control::apply_reflection_probe_capture_requests;
pub use post_process::{CustomPostProcessPass, CustomPostProcessStack, PostProcessInput, ScreenSpaceOutlines, ScreenSpaceReflections, SCREEN_SPACE_OUTLINES_PASS_ID, SCREEN_SPACE_REFLECTIONS_PASS_ID};
pub(crate) use post_process::{BLOOM_PASS_ID, DEPTH_OF_FIELD_PASS_ID, MOTION_BLUR_PASS_ID};
pub use settings::{AdapterPreference, AmbientOcclusionMode, AntiAliasingMode, PresentModePreference, RenderSettings, ShadowFilterMode};
pub use stats::RenderStats;
