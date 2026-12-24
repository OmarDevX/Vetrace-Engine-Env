//! Stands in for `dlss.rs` in builds without DLSS.

use vetrace_render::extension::wgpu;

use crate::DlssSupport;

#[derive(Default)]
pub(crate) struct Dlss;

impl Dlss {
    pub fn create_instance(&mut self, _descriptor: &wgpu::InstanceDescriptor) -> Option<wgpu::Instance> { None }

    pub fn create_device(
        &mut self,
        _adapter: &wgpu::Adapter,
        _descriptor: &wgpu::DeviceDescriptor<'_>,
    ) -> Option<Result<(wgpu::Device, wgpu::Queue), String>> { None }

    pub fn attach(&mut self, _device: &wgpu::Device) {}
    pub fn start(&mut self) {}
    pub fn ready(&self) -> bool { false }
    pub fn support(&self) -> DlssSupport { DlssSupport::NotBuilt }
}
