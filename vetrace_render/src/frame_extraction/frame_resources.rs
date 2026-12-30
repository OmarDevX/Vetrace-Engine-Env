use super::*;

pub(super) fn valid_cubemap_handle(
    assets: Option<&RenderAssets>,
    handle: Option<CubemapHandle>,
) -> Option<CubemapHandle> {
    handle.filter(|handle| {
        assets
            .and_then(|assets| assets.cubemaps.get(&handle.0))
            .is_some_and(|cubemap| cubemap.is_valid())
    })
}

pub(super) fn extract_environment(
    engine: &Engine,
    assets: Option<&RenderAssets>,
) -> Option<RenderEnvironment> {
    engine
        .get_resource::<EnvironmentCubemap>()
        .filter(|environment| environment.enabled)
        .map(|environment| RenderEnvironment {
            primary: valid_cubemap_handle(assets, environment.primary),
            secondary: valid_cubemap_handle(assets, environment.secondary),
            transition: environment.transition.clamp(0.0, 1.0),
            intensity: environment.intensity.max(0.0),
            rotation_radians: environment.rotation_radians,
            draw_sky: environment.draw_sky,
            diffuse_ibl: environment.diffuse_ibl,
            specular_ibl: environment.specular_ibl,
            sun: None,
        })
        .filter(|environment| environment.primary.is_some() || environment.secondary.is_some())
}

pub(super) fn sky_sun(engine: &Engine) -> Option<SkySun> {
    engine.get_resource::<EnvironmentCubemap>().filter(|environment| environment.enabled)?.sun
}

/// The disc for the light that extraction found, whose real brightness would only
/// be glare: as bright as the light, but never so much that its color is lost.
pub(super) fn sun_disc(sun: SkySun, light: Option<(Vec3, Vec3)>) -> Option<RenderSkySun> {
    const BRIGHTEST: f32 = 25.0;
    let (direction, light) = light.or_else(|| sun.light.is_none().then_some((DEFAULT_SUN_DIRECTION, sun.tint)))?;
    let radiance = light.max(Vec3::ZERO) / (std::f32::consts::PI * sun.angular_radius.powi(2)).max(1.0e-9);
    let brightest = radiance.max_element();
    (sun.angular_radius > 0.0 && brightest > 0.0).then(|| RenderSkySun {
        direction: -direction.normalize_or_zero(),
        radiance: radiance * (BRIGHTEST / brightest).min(1.0),
        angular_radius: sun.angular_radius,
    })
}

/// The engine's own effects, in order.
pub(super) fn extract_effects(engine: &Engine, post_processing: &PostProcessing, camera: &Camera) -> Vec<CustomPostProcessPass> {
    let reflections = engine.get_resource::<ScreenSpaceReflections>().filter(|ssr| ssr.enabled);
    let outlines = engine.get_resource::<ScreenSpaceOutlines>().filter(|outlines| outlines.enabled);
    let mut effects: Vec<_> = reflections
        .map(ScreenSpaceReflections::as_custom_post_process_pass)
        .into_iter()
        .chain(outlines.map(ScreenSpaceOutlines::as_custom_post_process_pass))
        .collect();
    effects.sort_by_key(|pass| pass.order);
    let lens = &post_processing.depth_of_field;
    if lens.enabled && lens.lens_width > 0.0 { effects.push(depth_of_field_pass(lens, camera)); }
    let motion = &post_processing.motion_blur;
    if motion.enabled && motion.shutter_time > 0.0 { effects.push(motion_blur_pass(motion.shutter_time, camera)); }
    if post_processing.bloom.enabled { effects.push(bloom_pass(&post_processing.bloom)); }
    effects
}

pub(super) fn extract_custom_post_process_passes(engine: &Engine) -> Vec<CustomPostProcessPass> {
    let single = engine.get_resource::<CustomPostProcessPass>();
    let stack = engine.get_resource::<CustomPostProcessStack>();
    let mut passes = Vec::new();
    for pass in single.into_iter().chain(stack.iter().flat_map(|stack| &stack.passes)).filter(|pass| pass.enabled) {
        upsert_custom_post_process_pass(&mut passes, pass.clone());
    }
    passes.sort_by_key(|pass| pass.order);
    passes
}
