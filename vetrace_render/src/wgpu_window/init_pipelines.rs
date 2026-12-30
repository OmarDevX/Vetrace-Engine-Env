use super::*;

// Default WGPU render pipelines created during window initialization.

pub(super) struct InitialPipelines {
    pub(super) default_pipeline: wgpu::RenderPipeline,
    pub(super) default_double_sided_pipeline: wgpu::RenderPipeline,
    pub(super) transparent_pipeline: wgpu::RenderPipeline,
    pub(super) transparent_double_sided_pipeline: wgpu::RenderPipeline,
    pub(super) soft_pipelines: SoftPipelines,
    pub(super) sky_pipeline: wgpu::RenderPipeline,
    pub(super) shadow_pipeline: wgpu::RenderPipeline,
    pub(super) evsm_moment_pipeline: wgpu::RenderPipeline,
    pub(super) evsm_blur_pipeline: wgpu::RenderPipeline,
    pub(super) ssao_pipeline: wgpu::RenderPipeline,
    pub(super) ssao_blur_pipeline: wgpu::RenderPipeline,
    pub(super) ssao_composite_pipeline: wgpu::RenderPipeline,
    pub(super) outline_mask_pipeline: wgpu::RenderPipeline,
    pub(super) outline_overlay_pipeline: wgpu::RenderPipeline,
    pub(super) overlay_pipeline: wgpu::RenderPipeline,
    pub(super) surface_buffer_pipelines: SurfaceBufferPipelines,
}

pub(super) fn create_initial_pipelines(
    device: &wgpu::Device,
    surface_info: GpuSurfaceConfig,
    layouts: &InitialLayouts,
) -> InitialPipelines {
    let light = GpuSurfaceConfig { format: LIGHT_FORMAT };
    let default_pipeline = create_object_pipeline(
        device,
        light,
        &layouts.material_layout,
        &layouts.camera_layout,
        &layouts.environment_layout,
        DEFAULT_FRAGMENT_WGSL,
        "vetrace default object pipeline",
        true,
        wgpu::CompareFunction::LessEqual,
        Some(wgpu::Face::Back),
    );
    let default_double_sided_pipeline = create_object_pipeline(
        device,
        light,
        &layouts.material_layout,
        &layouts.camera_layout,
        &layouts.environment_layout,
        DEFAULT_FRAGMENT_WGSL,
        "vetrace default double-sided object pipeline",
        true,
        wgpu::CompareFunction::LessEqual,
        None,
    );
    let transparent_pipeline = create_object_pipeline(
        device,
        light,
        &layouts.material_layout,
        &layouts.camera_layout,
        &layouts.environment_layout,
        DEFAULT_FRAGMENT_WGSL,
        "vetrace transparent object pipeline",
        false,
        wgpu::CompareFunction::LessEqual,
        Some(wgpu::Face::Back),
    );
    let transparent_double_sided_pipeline = create_object_pipeline(
        device,
        light,
        &layouts.material_layout,
        &layouts.camera_layout,
        &layouts.environment_layout,
        DEFAULT_FRAGMENT_WGSL,
        "vetrace transparent double-sided object pipeline",
        false,
        wgpu::CompareFunction::LessEqual,
        None,
    );
    InitialPipelines {
        default_pipeline,
        default_double_sided_pipeline,
        transparent_pipeline,
        transparent_double_sided_pipeline,
        soft_pipelines: SoftPipelines::new(device, light, &layouts.material_layout, &layouts.camera_layout, &layouts.environment_layout),
        sky_pipeline: create_sky_pipeline(device, light, &layouts.camera_layout, &layouts.environment_layout),
        shadow_pipeline: create_shadow_pipeline(device, &layouts.shadow_material_layout, &layouts.camera_layout),
        evsm_moment_pipeline: create_evsm_moment_pipeline(device, &layouts.evsm_moment_layout),
        evsm_blur_pipeline: create_evsm_blur_pipeline(device, &layouts.evsm_blur_layout),
        ssao_pipeline: create_ssao_pipeline(device, &layouts.ssao_layout),
        ssao_blur_pipeline: create_ssao_blur_pipeline(device, &layouts.ssao_blur_layout),
        ssao_composite_pipeline: create_ssao_composite_pipeline(device, &layouts.ssao_composite_layout, light),
        outline_mask_pipeline: create_outline_mask_pipeline(
            device,
            light,
            &layouts.material_layout,
            &layouts.camera_layout,
        ),
        outline_overlay_pipeline: create_outline_overlay_pipeline(
            device,
            light,
            &layouts.material_layout,
            &layouts.camera_layout,
        ),
        overlay_pipeline: create_overlay_pipeline(device, surface_info),
        surface_buffer_pipelines: create_surface_buffer_pipelines(device, &layouts.material_layout, &layouts.camera_layout),
    }
}
