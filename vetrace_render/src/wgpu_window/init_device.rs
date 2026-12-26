use super::*;

// WGPU adapter/device initialization helpers.

pub(super) struct InitialDevice {
    pub(super) adapter: wgpu::Adapter,
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
    #[cfg(feature = "profiler")]
    pub(super) gpu_timestamp_profiler: Option<GpuTimestampProfiler>,
}

/// The GPU instance and the window's surface, from an extension that needs its
/// own instance if that one can draw to the window.
#[cfg(feature = "wgpu_window")]
pub(super) async fn create_window_instance(
    window: &std::sync::Arc<winit::window::Window>,
    adapter_preference: AdapterPreference,
    extensions: &mut [Box<dyn crate::extension::RenderExtension>],
) -> Result<(wgpu::Instance, wgpu::Surface<'static>), String> {
    let descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if let Some(instance) = extensions.iter_mut().find_map(|extension| extension.create_instance(&descriptor)) {
        if let Ok(surface) = instance.create_surface(window.clone()) {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: adapter_preference.wgpu_power_preference(),
                    compatible_surface: Some(&surface),
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                })
                .await;
            if adapter.is_ok() {
                return Ok((instance, surface));
            }
        }
        eprintln!("vetrace_render: an extension's GPU instance cannot draw to this window; using the default");
    }
    let instance = wgpu::Instance::default();
    let surface = instance
        .create_surface(window.clone())
        .map_err(|err| format!("failed to create WGPU surface: {err}"))?;
    Ok((instance, surface))
}

pub(super) async fn request_initial_device(
    instance: &wgpu::Instance,
    surface: &wgpu::Surface<'_>,
    adapter_preference: AdapterPreference,
    extensions: &mut [Box<dyn crate::extension::RenderExtension>],
) -> Result<InitialDevice, String> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: adapter_preference.wgpu_power_preference(),
            compatible_surface: Some(surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .map_err(|err| format!("no suitable WGPU adapter found: {err}"))?;
    eprintln!("vetrace_render: WGPU adapter preference {:?}, selected adapter: {:?}", adapter_preference, adapter.get_info());

    let mut wanted_features = wgpu::Features::TEXTURE_COMPRESSION_BC;
    if cfg!(feature = "profiler") { wanted_features |= wgpu::Features::TIMESTAMP_QUERY; }
    let required_features = wanted_features & adapter.features();
    let mut request = crate::extension::DeviceRequest {
        features: required_features,
        limits: wgpu::Limits::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
    };
    for extension in extensions.iter_mut() {
        extension.configure_device(&adapter, &mut request);
    }
    let extended = !extensions.is_empty();
    let descriptor = device_descriptor(&request);
    let created = extensions.iter_mut().find_map(|extension| extension.create_device(&adapter, &descriptor));
    let created = match created {
        Some(Ok(device)) => Some(device),
        Some(Err(err)) => {
            eprintln!("vetrace_render: an extension could not create the GPU device ({err}); creating it without");
            None
        }
        None => None,
    };
    let requested = match created {
        Some(device) => Ok(device),
        None => request_device(&adapter, request).await,
    };
    let (device, queue) = match requested {
        Ok(device) => device,
        // An optional extension must never stop the game from starting.
        Err(err) if extended => {
            eprintln!("vetrace_render: GPU device with extension features failed ({err}); retrying without them");
            let base = crate::extension::DeviceRequest {
                features: required_features,
                limits: wgpu::Limits::default(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
            };
            request_device(&adapter, base).await?
        }
        Err(err) => return Err(err),
    };

    device.on_uncaptured_error(std::sync::Arc::new(|error: wgpu::Error| match error {
        wgpu::Error::OutOfMemory { .. } => panic!(
            "the graphics card is out of memory. Close other programs that use it, or give the models smaller textures"
        ),
        error => panic!("wgpu error: {error}"),
    }));

    #[cfg(feature = "profiler")]
    let gpu_timestamp_profiler = if required_features.contains(wgpu::Features::TIMESTAMP_QUERY) {
        Some(GpuTimestampProfiler::new(&device, &queue))
    } else {
        None
    };

    Ok(InitialDevice {
        adapter,
        device,
        queue,
        #[cfg(feature = "profiler")]
        gpu_timestamp_profiler,
    })
}

async fn request_device(
    adapter: &wgpu::Adapter,
    request: crate::extension::DeviceRequest,
) -> Result<(wgpu::Device, wgpu::Queue), String> {
    adapter
        .request_device(&device_descriptor(&request))
        .await
        .map_err(|err| err.to_string())
}

fn device_descriptor(request: &crate::extension::DeviceRequest) -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor {
        label: Some("vetrace wgpu device"),
        required_features: request.features,
        required_limits: request.limits.clone(),
        experimental_features: request.experimental_features,
        memory_hints: wgpu::MemoryHints::default(),
        trace: wgpu::Trace::Off,
    }
}
