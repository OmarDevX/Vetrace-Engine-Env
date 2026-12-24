use super::*;

// WGPU adapter/device initialization helpers.

pub(super) struct InitialDevice {
    pub(super) adapter: wgpu::Adapter,
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
    #[cfg(feature = "profiler")]
    pub(super) gpu_timestamp_profiler: Option<GpuTimestampProfiler>,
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

    #[cfg(feature = "profiler")]
    let mut required_features = wgpu::Features::empty();
    #[cfg(feature = "profiler")]
    {
        if adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            required_features |= wgpu::Features::TIMESTAMP_QUERY;
        }
    }
    #[cfg(not(feature = "profiler"))]
    let required_features = wgpu::Features::empty();
    let mut request = crate::extension::DeviceRequest {
        features: required_features,
        limits: wgpu::Limits::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
    };
    for extension in extensions.iter_mut() {
        extension.configure_device(&adapter, &mut request);
    }
    let extended = !extensions.is_empty();
    let (device, queue) = match request_device(&adapter, request).await {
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
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("vetrace wgpu device"),
            required_features: request.features,
            required_limits: request.limits,
            experimental_features: request.experimental_features,
            memory_hints: wgpu::MemoryHints::default(),
            trace: wgpu::Trace::Off,
        })
        .await
        .map_err(|err| err.to_string())
}
