//! DLSS Ray Reconstruction: the GPU instance and device it needs, and the SDK.

use std::sync::{Arc, Mutex};

use dlss_wgpu::{DlssSdk, FeatureSupport};
use uuid::Uuid;
use vetrace_render::extension::wgpu;

use crate::DlssSupport;

/// How NVIDIA's libraries know this engine.
const PROJECT_ID: Uuid = Uuid::from_u128(0x87f710cd_12c1_410f_bd7f_2ff8ff3c54bf);

#[derive(Default)]
pub(crate) struct Dlss {
    support: FeatureSupport,
    /// Set once the device was created with DLSS's extensions.
    device: Option<wgpu::Device>,
    /// Set once attached to a device.
    attached: bool,
    /// Created when the mode is first used, as creating it makes NVIDIA's
    /// library look for updates.
    sdk: Option<Arc<Mutex<DlssSdk>>>,
    failed: bool,
}

impl Dlss {
    pub fn create_instance(&mut self, descriptor: &wgpu::InstanceDescriptor) -> Option<wgpu::Instance> {
        // Checked first: a process in which NVIDIA's SDK failed to start for
        // want of its libraries crashes on exit.
        if !libraries_found() {
            self.fail("DLSS_SDK does not point at a DLSS SDK with the Ray Reconstruction library".into());
            return None;
        }
        dlss_wgpu::create_instance(PROJECT_ID, descriptor, &mut self.support)
            .map_err(|err| self.fail(format!("no Vulkan instance for it: {err}")))
            .ok()
    }

    pub fn create_device(
        &mut self,
        adapter: &wgpu::Adapter,
        descriptor: &wgpu::DeviceDescriptor<'_>,
    ) -> Option<Result<(wgpu::Device, wgpu::Queue), String>> {
        // Asking other GPUs only produces errors from NVIDIA's library.
        const NVIDIA: u32 = 0x10de;
        if self.failed {
            return None;
        }
        let info = adapter.get_info();
        if info.vendor != NVIDIA || info.backend != wgpu::Backend::Vulkan {
            self.fail(format!("{} is not an NVIDIA GPU on Vulkan", info.name));
            return None;
        }
        let created = dlss_wgpu::request_device(
            PROJECT_ID,
            adapter,
            descriptor,
            &mut self.support,
            Some(descriptor.required_limits.clone()),
        );
        Some(match created {
            Ok((device, queue)) => {
                self.device = Some(device.clone());
                Ok((device, queue))
            }
            Err(err) => Err(err.to_string()),
        })
    }

    pub fn attach(&mut self, device: &wgpu::Device) {
        self.attached = true;
        // The engine may have fallen back to a device of its own.
        if self.device.as_ref() != Some(device) {
            self.device = None;
        }
    }

    /// Loads the SDK, the first time the mode is wanted.
    pub fn start(&mut self) {
        if self.sdk.is_some() || self.support() != DlssSupport::Supported {
            return;
        }
        let Some(device) = self.device.clone() else { return; };
        match DlssSdk::new(PROJECT_ID, device) {
            Ok(sdk) => {
                eprintln!("vetrace_raytracing: DLSS Ray Reconstruction is supported");
                self.sdk = Some(sdk);
            }
            Err(err) => self.fail(format!("the SDK did not start: {err}")),
        }
    }

    /// Whether frames can be given to DLSS.
    pub fn ready(&self) -> bool { self.sdk.is_some() && self.support() == DlssSupport::Supported }

    pub fn support(&self) -> DlssSupport {
        let extensions = self.support.ray_reconstruction_supported && self.support.super_resolution_supported;
        let device = !self.attached || self.device.is_some();
        if extensions && device && !self.failed { DlssSupport::Supported } else { DlssSupport::Unsupported }
    }

    fn fail(&mut self, reason: String) {
        self.failed = true;
        eprintln!("vetrace_raytracing: DLSS is unavailable, {reason}");
    }
}

/// Whether the library NVIDIA's loader will look for is where the crate tells it
/// to look.
fn libraries_found() -> bool {
    let (platform, library) = if cfg!(windows) {
        ("Windows_x86_64", "nvngx_dlssd")
    } else {
        ("Linux_x86_64", "libnvidia-ngx-dlssd")
    };
    let Some(sdk) = std::env::var_os("DLSS_SDK") else { return false; };
    let directory = std::path::Path::new(&sdk).join("lib").join(platform).join("rel");
    std::fs::read_dir(directory).is_ok_and(|mut entries| {
        entries.any(|entry| entry.is_ok_and(|entry| entry.file_name().to_string_lossy().starts_with(library)))
    })
}
