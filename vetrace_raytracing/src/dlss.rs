//! DLSS Ray Reconstruction: the GPU instance and device it needs, and the SDK.

use std::sync::{Arc, Mutex};

use dlss_wgpu::ray_reconstruction::{
    DlssRayReconstruction, DlssRayReconstructionDepthMode, DlssRayReconstructionRenderParameters,
    DlssRayReconstructionRoughnessMode, DlssRayReconstructionSpecularGuide,
};
use dlss_wgpu::{DlssFeatureFlags, DlssPerfQualityMode, DlssSdk, FeatureSupport};
use uuid::Uuid;
use vetrace_render::extension::wgpu;

use crate::upscale::UpscaleFrame;
use crate::{DlssQuality, DlssSupport};

/// How NVIDIA's libraries know this engine.
const PROJECT_ID: Uuid = Uuid::from_u128(0x87f710cd_12c1_410f_bd7f_2ff8ff3c54bf);

/// NVIDIA's library, for renderers that drive a [`crate::PathTracer`] themselves. Call
/// the functions in the order they are listed, `render_size` and `evaluate` each frame.
#[derive(Default)]
pub struct Dlss {
    support: FeatureSupport,
    /// Set once the device was created with DLSS's extensions.
    device: Option<wgpu::Device>,
    adapter: Option<wgpu::Adapter>,
    /// The Ray Reconstruction feature for an output size and quality. Before
    /// `sdk`, so that it is released first.
    feature: Option<(DlssRayReconstruction, ((u32, u32), DlssQuality))>,
    /// Set once attached to a device.
    attached: bool,
    /// Created when the mode is first used, as creating it makes NVIDIA's
    /// library look for updates.
    sdk: Option<Arc<Mutex<DlssSdk>>>,
    failed: bool,
    /// Why, until someone who wants the mode was told.
    complaint: Option<String>,
}

impl Dlss {
    pub fn create_instance(&mut self, descriptor: &wgpu::InstanceDescriptor) -> Option<wgpu::Instance> {
        // Checked first: a process in which NVIDIA's SDK failed to start for
        // want of its libraries crashes on exit.
        if !libraries_found() {
            self.fail("its Ray Reconstruction library is neither next to the program nor in the SDK that DLSS_SDK names".into());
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
                self.adapter = Some(adapter.clone());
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

    /// Loads the SDK, the first time the mode is wanted, or says why not.
    pub fn start(&mut self) {
        if let Some(reason) = self.complaint.take() {
            eprintln!("vetrace_raytracing: DLSS is unavailable, {reason}");
        }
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

    /// The size to trace at for a picture of `output` size, or `None` if DLSS
    /// cannot make one.
    pub fn render_size(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output: (u32, u32),
        quality: DlssQuality,
    ) -> Option<(u32, u32)> {
        let sdk = self.sdk.clone().filter(|_| !self.failed)?;
        if !self.feature.as_ref().is_some_and(|(_, made_for)| *made_for == (output, quality)) {
            self.feature = None;
            let created = DlssRayReconstruction::new(
                [output.0, output.1],
                match quality {
                    DlssQuality::Quality => DlssPerfQualityMode::Quality,
                    DlssQuality::Balanced => DlssPerfQualityMode::Balanced,
                    DlssQuality::Performance => DlssPerfQualityMode::Performance,
                },
                DlssFeatureFlags::HighDynamicRange | DlssFeatureFlags::LowResolutionMotionVectors,
                DlssRayReconstructionRoughnessMode::Packed,
                DlssRayReconstructionDepthMode::Linear,
                sdk,
                device,
                queue,
            );
            match created {
                Ok(feature) => self.feature = Some((feature, (output, quality))),
                Err(err) => self.fail(format!("Ray Reconstruction could not start at {}x{}: {err}", output.0, output.1)),
            }
        }
        self.feature.as_ref().map(|(feature, _)| feature.render_resolution().into())
    }

    /// DLSS's commands for this frame. They must be submitted directly after
    /// `encoder`, in the same submission.
    pub fn evaluate(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &UpscaleFrame<'_>) -> Option<wgpu::CommandBuffer> {
        let ((feature, _), adapter) = (self.feature.as_mut()?, self.adapter.as_ref()?);
        let [color, diffuse_albedo, specular_albedo, normals, depth, motion_vectors, specular_motion, responsivity] = frame.inputs;
        let parameters = DlssRayReconstructionRenderParameters {
            diffuse_albedo,
            specular_albedo,
            normals,
            roughness: None,
            color,
            depth,
            motion_vectors,
            specular_guide: DlssRayReconstructionSpecularGuide::SpecularMotionVectors(specular_motion),
            transparency_overlay: None,
            color_before_transparency: None,
            screen_space_subsurface_scattering_guide: None,
            depth_of_field_guide: None,
            responsivity_mask: Some(responsivity),
            alpha: None,
            dlss_output_alpha: None,
            dlss_output: frame.output,
            reset: frame.reset,
            // DLSS counts from the sample back to the pixel's centre.
            jitter_offset: frame.jitter.map(|offset| -offset),
            partial_texture_size: None,
            motion_vector_scale: None,
        };
        match feature.render(parameters, encoder, adapter) {
            Ok(commands) => Some(commands),
            Err(err) => {
                self.fail(format!("it failed on a frame: {err}"));
                None
            }
        }
    }

    pub fn support(&self) -> DlssSupport {
        let extensions = self.support.ray_reconstruction_supported && self.support.super_resolution_supported;
        let device = !self.attached || self.device.is_some();
        if extensions && device && !self.failed { DlssSupport::Supported } else { DlssSupport::Unsupported }
    }

    fn fail(&mut self, reason: String) {
        self.failed = true;
        self.complaint = Some(reason);
    }
}

/// Whether NVIDIA's loader will find its library: in the SDK, or next to the
/// executable, where a game ships it.
fn libraries_found() -> bool {
    let (platform, library) = if cfg!(windows) {
        ("Windows_x86_64", "nvngx_dlssd")
    } else {
        ("Linux_x86_64", "libnvidia-ngx-dlssd")
    };
    let sdk = std::env::var_os("DLSS_SDK").map(|sdk| std::path::Path::new(&sdk).join("lib").join(platform).join("rel"));
    let game = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_owned()));
    [sdk, game].into_iter().flatten().any(|directory| {
        std::fs::read_dir(directory).is_ok_and(|mut entries| {
            entries.any(|entry| entry.is_ok_and(|entry| entry.file_name().to_string_lossy().starts_with(library)))
        })
    })
}
