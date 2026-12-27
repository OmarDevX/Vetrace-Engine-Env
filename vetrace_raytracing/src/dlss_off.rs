//! Stands in for `dlss.rs` in builds without DLSS.

use vetrace_render::extension::wgpu;

use crate::upscale::UpscaleFrame;
use crate::{DlssQuality, DlssSupport};

/// NVIDIA's library, for renderers that drive a [`crate::PathTracer`] themselves. Call
/// the functions in the order they are listed, `render_size` and `evaluate` each frame.
#[derive(Default)]
pub struct Dlss;

impl Dlss {
    pub fn create_instance(&mut self, _descriptor: &wgpu::InstanceDescriptor) -> Option<wgpu::Instance> { None }

    pub fn create_device(
        &mut self,
        _adapter: &wgpu::Adapter,
        _descriptor: &wgpu::DeviceDescriptor<'_>,
    ) -> Option<Result<(wgpu::Device, wgpu::Queue), String>> { None }

    pub fn attach(&mut self, _device: &wgpu::Device) {}
    pub fn start(&mut self) {}
    pub fn render_size(
        &mut self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _output: (u32, u32),
        _quality: DlssQuality,
    ) -> Option<(u32, u32)> { None }

    pub fn evaluate(&mut self, _encoder: &mut wgpu::CommandEncoder, _frame: &UpscaleFrame<'_>) -> Option<wgpu::CommandBuffer> {
        None
    }

    pub fn support(&self) -> DlssSupport { DlssSupport::NotBuilt }
}
