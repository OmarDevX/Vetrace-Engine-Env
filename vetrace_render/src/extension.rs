//! Hook for renderer features that live in their own crate.
//!
//! A [`RenderExtension`] can ask for optional GPU features before the device is
//! created and can draw the 3D scene in place of the built-in raster pass. The
//! engine keeps ownership of the window, surface, custom-shader materials,
//! post-processing, 2D, and UI, so an extension only deals with the scene.
//!
//! Plugins register extensions from [`vetrace_core::Plugin::configure`], which
//! runs for every plugin before the render plugin creates the GPU device:
//!
//! ```ignore
//! fn configure(&mut self, engine: &mut Engine) -> Result<(), Box<dyn Error>> {
//!     RenderExtensions::register(engine, MyExtension::default());
//!     Ok(())
//! }
//! ```

use std::sync::Arc;

use glam::Mat4;
use vetrace_core::Engine;

use crate::backend::{RenderFrame, RenderObject};
use crate::components::TextureHandle;
use crate::resources::RenderAssets;
use crate::wgpu_window::{IndexedGeometry, WgpuRenderer};

pub use crate::wgpu_window::{FogVolume, GpuVertex as SceneVertex, FOG_LIGHT_WGSL, FOG_WGSL};
pub use wgpu;

/// Depth format of [`SceneContext::depth_view`].
pub const SCENE_DEPTH_FORMAT: wgpu::TextureFormat = crate::wgpu_window::DEPTH_FORMAT;

/// WGSL functions that turn light into the colours of the screen, and back.
pub const TONE_MAPPING_WGSL: &str = include_str!("wgpu_window/tone_mapping.wgsl");

/// Device features and limits an extension would like. If the adapter refuses
/// the combined request, the renderer starts without them, so extensions must
/// check `device.features()` in [`RenderExtension::attach`].
pub struct DeviceRequest {
    pub features: wgpu::Features,
    pub limits: wgpu::Limits,
    /// Needed for any `EXPERIMENTAL_*` feature.
    pub experimental_features: wgpu::ExperimentalFeatures,
}

/// Renderer feature provided by an external crate.
pub trait RenderExtension: 'static {
    fn name(&self) -> &'static str;

    /// Creates the GPU instance, for APIs that need instance extensions of
    /// their own. Only asked for windows the engine opens itself. `None` leaves
    /// it to the engine, as does an instance that cannot draw to the window.
    fn create_instance(&mut self, _descriptor: &wgpu::InstanceDescriptor) -> Option<wgpu::Instance> { None }

    /// Creates the device and queue, for APIs that need device extensions of
    /// their own. `None` or an error leaves it to the engine.
    fn create_device(
        &mut self,
        _adapter: &wgpu::Adapter,
        _descriptor: &wgpu::DeviceDescriptor<'_>,
    ) -> Option<Result<(wgpu::Device, wgpu::Queue), String>> { None }

    /// Called once with the chosen adapter, before the device exists.
    fn configure_device(&mut self, _adapter: &wgpu::Adapter, _request: &mut DeviceRequest) {}

    /// Called once with the live device.
    fn attach(&mut self, _device: &wgpu::Device, _queue: &wgpu::Queue) {}

    /// Called every frame before the scene is extracted. Read settings from
    /// engine resources or publish statistics here.
    fn sync(&mut self, _engine: &mut Engine) {}

    /// Whether [`Self::render_scene`] draws this frame's main view. The first
    /// extension that returns `true` wins; the raster scene pass, ambient
    /// occlusion, and unneeded shadow passes are skipped.
    fn replaces_scene(&self, _frame: &RenderFrame) -> bool { false }

    /// Whether [`Self::render_scene`] looks through `PostProcessing::depth_of_field`'s lens,
    /// so that nothing has to be blurred afterwards.
    fn has_lens(&self) -> bool { false }

    /// Whether [`Self::render_scene`] draws this object, which has no custom
    /// shader. The engine rasterizes the others on top.
    fn draws_object(&self, _object: &RenderObject) -> bool { true }

    /// The fog that [`Self::render_scene`] made, for what the engine rasterizes on top.
    fn fog(&self) -> Option<&FogVolume> { None }

    /// Draw every object without a custom shader that [`Self::draws_object`]
    /// into [`SceneContext::color_view`] and [`SceneContext::depth_view`].
    /// The rest are rasterized on top afterwards and depth tested against what
    /// was written here.
    fn render_scene(&mut self, _context: &mut SceneContext<'_>) {}
}

/// Extensions waiting for the renderer to be created, stored as a resource.
#[derive(Default)]
pub struct RenderExtensions(pub(crate) Vec<Box<dyn RenderExtension>>);

impl RenderExtensions {
    pub fn register(engine: &mut Engine, extension: impl RenderExtension) {
        if !engine.contains_resource::<Self>() {
            engine.insert_resource(Self::default());
        }
        if let Some(extensions) = engine.get_resource_mut::<Self>() {
            extensions.0.push(Box::new(extension));
        }
    }

    pub(crate) fn take(engine: &mut Engine) -> Self {
        engine.remove_resource::<Self>().unwrap_or_default()
    }

    pub fn push(&mut self, extension: impl RenderExtension) { self.0.push(Box::new(extension)); }
    pub fn len(&self) -> usize { self.0.len() }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
}

/// Local-space triangles of one object, after skinning.
#[derive(Clone)]
pub struct SceneGeometry {
    /// Shared by every object that can reuse the same buffers.
    pub key: u64,
    /// Changes when the contents behind `key` change.
    pub revision: u64,
    pub(crate) geometry: Arc<IndexedGeometry>,
}

impl SceneGeometry {
    pub fn vertices(&self) -> &[SceneVertex] { &self.geometry.vertices }
    /// `None` for non-indexed triangle lists.
    pub fn indices(&self) -> Option<&[u32]> { self.geometry.indices.as_deref() }
}

/// Builds an object's geometry without a renderer. Prefer
/// [`SceneContext::geometry`] while rendering, which caches static meshes.
pub fn scene_geometry(object: &RenderObject, assets: Option<&RenderAssets>) -> Option<SceneGeometry> {
    crate::wgpu_window::uncached_scene_geometry(object, assets)
}

/// Everything an extension needs to draw the main view.
pub struct SceneContext<'a> {
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub frame: &'a RenderFrame,
    pub assets: Option<&'a RenderAssets>,
    pub(crate) renderer: &'a mut WgpuRenderer,
    pub(crate) color_view: wgpu::TextureView,
    pub(crate) depth_view: wgpu::TextureView,
    pub(crate) background: [f32; 4],
}

impl SceneContext<'_> {
    pub fn device(&self) -> wgpu::Device { self.renderer.device().clone() }
    pub fn queue(&self) -> wgpu::Queue { self.renderer.queue().clone() }
    /// Output size in physical pixels.
    pub fn size(&self) -> (u32, u32) { self.renderer.dimensions() }
    /// Takes light, multiplied by the frame's exposure. Tone mapping comes after.
    pub fn color_view(&self) -> &wgpu::TextureView { &self.color_view }
    pub fn color_format(&self) -> wgpu::TextureFormat { self.renderer.scene_color_format() }
    pub fn depth_view(&self) -> &wgpu::TextureView { &self.depth_view }
    /// Linear background colour used where no sky cubemap is drawn.
    pub fn background(&self) -> [f32; 4] { self.background }
    pub fn view_projection(&self) -> Mat4 {
        let (width, height) = self.size();
        crate::wgpu_window::camera_view_projection(&self.frame.camera, width, height)
    }

    /// Submits what has been recorded so far together with `commands`, directly
    /// after it, and carries on in a new [`Self::encoder`]. For libraries that
    /// record command buffers of their own which must follow the frame's.
    pub fn submit_with(&mut self, commands: wgpu::CommandBuffer) {
        let next = self.renderer.device().create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("vetrace wgpu frame, continued"),
        });
        let recorded = std::mem::replace(self.encoder, next);
        self.renderer.queue().submit([recorded.finish(), commands]);
    }

    /// Triangles for an object, cached unless it is skinned.
    pub fn geometry(&mut self, object: &RenderObject) -> Option<SceneGeometry> {
        self.renderer.scene_geometry(object, self.assets)
    }

    /// Mipmapped material texture shared with the raster renderer. Use
    /// `srgb: true` for base-colour and emissive maps.
    pub fn material_texture(&mut self, handle: TextureHandle, srgb: bool) -> Option<wgpu::TextureView> {
        self.renderer.scene_material_texture(handle, srgb, self.assets)
    }
}
