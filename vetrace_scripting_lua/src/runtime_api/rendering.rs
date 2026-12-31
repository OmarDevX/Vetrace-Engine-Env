use super::*;

pub(super) fn install_rendering_api(lua: &Lua, env: &Table) -> mlua::Result<()> {
    let rendering = lua.create_table()?;
    rendering.set("get", lua.create_function(|lua, key: String| {
        with_context(|engine, _, _, _, _, _| {
            if RAY_TRACING_SWITCHES.contains(&key.as_str()) { return Ok(Value::Boolean(ray_tracing_switch(engine, &key))); }
            if RAY_TRACING_KEYS.contains(&key.as_str()) {
                return ray_tracing_to_lua(engine, &key).map(|name| lua.create_string(name)).transpose()
                    .map(|name| name.map_or(Value::Nil, Value::String));
            }
            if POST_KEYS.contains(&key.as_str()) {
                // Auto focus moves it.
                let post = if key == "focus_distance" { PostProcessing::adapted(engine) } else { PostProcessing::current(engine) };
                return post_setting_to_lua(lua, &post, &key);
            }
            if SSR_KEYS.contains(&key.as_str()) {
                let ssr = engine.get_resource::<ScreenSpaceReflections>().cloned().unwrap_or_default();
                return Ok(ssr_setting_to_lua(&ssr, &key));
            }
            if OUTLINE_KEYS.contains(&key.as_str()) {
                let outlines = engine.get_resource::<ScreenSpaceOutlines>().cloned().unwrap_or_default();
                return Ok(outline_setting_to_lua(&outlines, &key));
            }
            let settings = engine.get_resource::<RenderSettings>().cloned().unwrap_or_default();
            render_setting_to_lua(lua, &settings, &key)
        })
    })?)?;
    rendering.set("set", lua.create_function(|_, (key, value): (String, Value)| {
        with_context(|engine, _, _, _, _, _| {
            if key == "ray_tracing" { return set_ray_tracing(engine, &expect_string(value, &key)?); }
            if key == "dlss_quality" { return set_dlss_quality(engine, &expect_string(value, &key)?); }
            if RAY_TRACING_SWITCHES.contains(&key.as_str()) {
                set_ray_tracing_switch(engine, &key, expect_bool(value, &key)?);
                return Ok(());
            }
            if POST_KEYS.contains(&key.as_str()) {
                let mut done = Ok(());
                PostProcessing::change(engine, |post| done = set_post_setting(post, &key, value));
                return done;
            }
            if SSR_KEYS.contains(&key.as_str()) {
                if engine.get_resource::<ScreenSpaceReflections>().is_none() {
                    engine.insert_resource(ScreenSpaceReflections::default());
                }
                let ssr = engine.get_resource_mut::<ScreenSpaceReflections>()
                    .ok_or_else(|| mlua::Error::external("screen-space reflections are unavailable"))?;
                return set_ssr_setting(ssr, &key, value);
            }
            if OUTLINE_KEYS.contains(&key.as_str()) {
                if engine.get_resource::<ScreenSpaceOutlines>().is_none() {
                    engine.insert_resource(ScreenSpaceOutlines::default());
                }
                let outlines = engine.get_resource_mut::<ScreenSpaceOutlines>()
                    .ok_or_else(|| mlua::Error::external("screen-space outlines are unavailable"))?;
                return set_outline_setting(outlines, &key, value);
            }
            let settings = engine
                .get_resource_mut::<RenderSettings>()
                .ok_or_else(|| mlua::Error::external("render settings are unavailable"))?;
            set_render_setting(settings, &key, value)
        })
    })?)?;
    env.set("Rendering", rendering)
}

pub(super) const RAY_TRACING_KEYS: &[&str] = &["ray_tracing", "ray_tracing_support", "dlss_quality"];
const RAY_TRACING_SWITCHES: &[&str] = &["caustics", "light_cache"];

/// `ray_tracing` is the mode in use, and `ray_tracing_support` the best one that
/// this computer has: unknown until the first frame has been drawn.
#[cfg(feature = "raytracing")]
fn ray_tracing_to_lua(engine: &vetrace_core::Engine, key: &str) -> Option<&'static str> {
    use vetrace_raytracing::{
        DlssQuality, DlssSupport, RaytracingMode, RaytracingSettings, RaytracingStats, RaytracingStatus,
    };
    if key == "dlss_quality" {
        return Some(match engine.get_resource::<RaytracingSettings>()?.dlss_quality {
            DlssQuality::Quality => "quality",
            DlssQuality::Balanced => "balanced",
            DlssQuality::Performance => "performance",
        });
    }
    if key == "ray_tracing" {
        return Some(match engine.get_resource::<RaytracingSettings>().and_then(RaytracingSettings::active_mode) {
            None => "off",
            Some(RaytracingMode::Denoised) => "denoised",
            Some(RaytracingMode::Dlss) => "dlss",
            Some(RaytracingMode::Reference) => "reference",
            Some(RaytracingMode::Raw) => "raw",
        });
    }
    let stats = engine.get_resource::<RaytracingStats>()?;
    match (stats.status, stats.dlss) {
        (RaytracingStatus::Waiting, _) => None,
        (RaytracingStatus::Unsupported, _) => Some("off"),
        (_, DlssSupport::Supported) => Some("dlss"),
        _ => Some("denoised"),
    }
}

#[cfg(feature = "raytracing")]
fn set_ray_tracing(engine: &mut vetrace_core::Engine, mode: &str) -> mlua::Result<()> {
    use vetrace_raytracing::{RaytracingMode, RaytracingSettings};
    let mode = match mode {
        "off" => None,
        "denoised" => Some(RaytracingMode::Denoised),
        "dlss" => Some(RaytracingMode::Dlss),
        "reference" => Some(RaytracingMode::Reference),
        "raw" => Some(RaytracingMode::Raw),
        other => return Err(mlua::Error::external(format!("unsupported ray tracing mode '{other}'"))),
    };
    let mut settings = engine.get_resource::<RaytracingSettings>().cloned().unwrap_or_default();
    settings.set_active_mode(mode);
    engine.insert_resource(settings);
    Ok(())
}

#[cfg(feature = "raytracing")]
fn set_dlss_quality(engine: &mut vetrace_core::Engine, quality: &str) -> mlua::Result<()> {
    use vetrace_raytracing::{DlssQuality, RaytracingSettings};
    let quality = match quality {
        "quality" => DlssQuality::Quality,
        "balanced" => DlssQuality::Balanced,
        "performance" => DlssQuality::Performance,
        other => return Err(mlua::Error::external(format!("unsupported DLSS quality '{other}'"))),
    };
    if let Some(settings) = engine.get_resource_mut::<RaytracingSettings>() { settings.dlss_quality = quality; }
    Ok(())
}

#[cfg(feature = "raytracing")]
fn ray_tracing_switch(engine: &vetrace_core::Engine, key: &str) -> bool {
    engine.get_resource::<vetrace_raytracing::RaytracingSettings>()
        .is_some_and(|settings| if key == "caustics" { settings.caustics } else { settings.light_cache })
}

#[cfg(feature = "raytracing")]
fn set_ray_tracing_switch(engine: &mut vetrace_core::Engine, key: &str, on: bool) {
    let Some(settings) = engine.get_resource_mut::<vetrace_raytracing::RaytracingSettings>() else { return; };
    *if key == "caustics" { &mut settings.caustics } else { &mut settings.light_cache } = on;
}

/// Builds without ray tracing say so, and leave it off when asked.
#[cfg(not(feature = "raytracing"))]
fn ray_tracing_to_lua(_: &vetrace_core::Engine, key: &str) -> Option<&'static str> {
    (key != "dlss_quality").then_some("off")
}

#[cfg(not(feature = "raytracing"))]
fn set_dlss_quality(_: &mut vetrace_core::Engine, _: &str) -> mlua::Result<()> { Ok(()) }

#[cfg(not(feature = "raytracing"))]
fn set_ray_tracing(_: &mut vetrace_core::Engine, mode: &str) -> mlua::Result<()> {
    match mode {
        "off" | "denoised" | "dlss" | "reference" | "raw" => Ok(()),
        other => Err(mlua::Error::external(format!("unsupported ray tracing mode '{other}'"))),
    }
}

/// Keys that live on `PostProcessing` rather than `RenderSettings`.
pub(super) const POST_KEYS: &[&str] = &[
    "bloom", "bloom_threshold", "bloom_intensity", "bloom_radius", "exposure", "auto_exposure",
    "min_exposure", "max_exposure", "tone_mapper", "temperature", "tint", "saturation", "contrast",
    "depth_of_field", "auto_focus", "focus_distance", "lens_width", "motion_blur", "shutter_time",
];

pub(super) fn post_setting_to_lua(lua: &Lua, post: &PostProcessing, key: &str) -> mlua::Result<Value> {
    Ok(match key {
        "bloom" => Value::Boolean(post.bloom.enabled),
        "bloom_threshold" => Value::Number(post.bloom.threshold.into()),
        "bloom_intensity" => Value::Number(post.bloom.intensity.into()),
        "bloom_radius" => Value::Number(post.bloom.radius.into()),
        "exposure" => Value::Number(post.exposure.into()),
        "auto_exposure" => Value::Boolean(post.auto_exposure),
        "min_exposure" => Value::Number(post.min_exposure.into()),
        "max_exposure" => Value::Number(post.max_exposure.into()),
        "tone_mapper" => Value::String(lua.create_string(match post.tone_mapper {
            ToneMapper::Off => "off",
            ToneMapper::Aces => "aces",
            ToneMapper::Neutral => "neutral",
            ToneMapper::Reinhard => "reinhard",
        })?),
        "temperature" => Value::Number(post.temperature.into()),
        "tint" => Value::Number(post.tint.into()),
        "saturation" => Value::Number(post.saturation.into()),
        "contrast" => Value::Number(post.contrast.into()),
        "depth_of_field" => Value::Boolean(post.depth_of_field.enabled),
        "auto_focus" => Value::Boolean(post.depth_of_field.auto_focus),
        "focus_distance" => Value::Number(post.depth_of_field.focus_distance.into()),
        "lens_width" => Value::Number(post.depth_of_field.lens_width.into()),
        "motion_blur" => Value::Boolean(post.motion_blur.enabled),
        "shutter_time" => Value::Number(post.motion_blur.shutter_time.into()),
        _ => Value::Nil,
    })
}

pub(super) fn set_post_setting(post: &mut PostProcessing, key: &str, value: Value) -> mlua::Result<()> {
    match key {
        "bloom" => post.bloom.enabled = expect_bool(value, key)?,
        "bloom_threshold" => post.bloom.threshold = expect_number(value, key)?.clamp(0.0, 4.0),
        "bloom_intensity" => post.bloom.intensity = expect_number(value, key)?.clamp(0.0, 4.0),
        "bloom_radius" => post.bloom.radius = expect_number(value, key)?.clamp(0.5, 32.0),
        "exposure" => post.exposure = expect_number(value, key)?.clamp(0.01, 100.0),
        "auto_exposure" => post.auto_exposure = expect_bool(value, key)?,
        "min_exposure" => post.min_exposure = expect_number(value, key)?.clamp(0.001, 1000.0),
        "max_exposure" => post.max_exposure = expect_number(value, key)?.clamp(0.001, 1000.0),
        "tone_mapper" => {
            post.tone_mapper = match expect_string(value, key)?.as_str() {
                "off" => ToneMapper::Off,
                "aces" => ToneMapper::Aces,
                "neutral" => ToneMapper::Neutral,
                "reinhard" => ToneMapper::Reinhard,
                other => return Err(mlua::Error::external(format!("unsupported tone mapper '{other}'"))),
            }
        }
        "temperature" => post.temperature = expect_number(value, key)?.clamp(-1.0, 1.0),
        "tint" => post.tint = expect_number(value, key)?.clamp(-1.0, 1.0),
        "saturation" => post.saturation = expect_number(value, key)?.clamp(0.0, 2.0),
        "contrast" => post.contrast = expect_number(value, key)?.clamp(0.5, 2.0),
        "depth_of_field" => post.depth_of_field.enabled = expect_bool(value, key)?,
        "auto_focus" => post.depth_of_field.auto_focus = expect_bool(value, key)?,
        "focus_distance" => post.depth_of_field.focus_distance = expect_number(value, key)?.max(0.01),
        "lens_width" => post.depth_of_field.lens_width = expect_number(value, key)?.max(0.0),
        "motion_blur" => post.motion_blur.enabled = expect_bool(value, key)?,
        "shutter_time" => post.motion_blur.shutter_time = expect_number(value, key)?.clamp(0.0, 1.0),
        other => return Err(mlua::Error::external(format!("unknown post-processing setting '{other}'"))),
    }
    Ok(())
}

/// Keys that live on the `ScreenSpaceOutlines` resource.
pub(super) const OUTLINE_KEYS: &[&str] = &[
    "outline", "outline_thickness", "outline_darkness", "outline_saturation",
    "outline_depth_threshold", "outline_normal_threshold", "outline_fade_start", "outline_fade_end",
];

pub(super) fn outline_setting_to_lua(outlines: &ScreenSpaceOutlines, key: &str) -> Value {
    match key {
        "outline" => Value::Boolean(outlines.enabled),
        "outline_thickness" => Value::Number(outlines.thickness.into()),
        "outline_darkness" => Value::Number(outlines.darkness.into()),
        "outline_saturation" => Value::Number(outlines.saturation.into()),
        "outline_depth_threshold" => Value::Number(outlines.depth_threshold.into()),
        "outline_normal_threshold" => Value::Number(outlines.normal_threshold.into()),
        "outline_fade_start" => Value::Number(outlines.fade_start.into()),
        "outline_fade_end" => Value::Number(outlines.fade_end.into()),
        _ => Value::Nil,
    }
}

pub(super) fn set_outline_setting(outlines: &mut ScreenSpaceOutlines, key: &str, value: Value) -> mlua::Result<()> {
    match key {
        "outline" => outlines.enabled = expect_bool(value, key)?,
        "outline_thickness" => outlines.thickness = expect_number(value, key)?.clamp(0.25, 6.0),
        "outline_darkness" => outlines.darkness = expect_number(value, key)?.clamp(0.0, 1.0),
        "outline_saturation" => outlines.saturation = expect_number(value, key)?.clamp(0.0, 2.0),
        "outline_depth_threshold" => outlines.depth_threshold = expect_number(value, key)?.clamp(0.001, 1.0),
        "outline_normal_threshold" => outlines.normal_threshold = expect_number(value, key)?.clamp(0.01, 2.0),
        "outline_fade_start" => outlines.fade_start = expect_number(value, key)?.max(0.0),
        "outline_fade_end" => outlines.fade_end = expect_number(value, key)?.max(0.1),
        other => return Err(mlua::Error::external(format!("unknown outline setting '{other}'"))),
    }
    Ok(())
}

/// A colour as a Lua table: `{ r, g, b }` (array) or `{ r = .., g = .., b = .. }`.
fn expect_color(value: Value, name: &str) -> mlua::Result<glam::Vec3> {
    let Value::Table(table) = value else {
        return Err(mlua::Error::external(format!("{name} expects a colour table {{r, g, b}}")));
    };
    let channel = |index: i64, key: &str| -> mlua::Result<f32> {
        let value: Option<f32> = table.get(key)?;
        match value {
            Some(value) => Ok(value),
            None => table.get::<f32>(index),
        }
    };
    Ok(glam::Vec3::new(channel(1, "r")?, channel(2, "g")?, channel(3, "b")?))
}

/// Keys that live on the `ScreenSpaceReflections` resource.
pub(super) const SSR_KEYS: &[&str] = &["ssr", "ssr_intensity", "ssr_max_distance", "ssr_max_steps", "ssr_temporal", "ssr_max_roughness"];

pub(super) fn ssr_setting_to_lua(ssr: &ScreenSpaceReflections, key: &str) -> Value {
    match key {
        "ssr" => Value::Boolean(ssr.enabled),
        "ssr_intensity" => Value::Number(ssr.intensity.into()),
        "ssr_max_distance" => Value::Number(ssr.max_distance.into()),
        "ssr_max_steps" => Value::Integer(ssr.max_steps.into()),
        "ssr_temporal" => Value::Boolean(ssr.temporal_enabled),
        "ssr_max_roughness" => Value::Number(ssr.max_roughness.into()),
        _ => Value::Nil,
    }
}

pub(super) fn set_ssr_setting(ssr: &mut ScreenSpaceReflections, key: &str, value: Value) -> mlua::Result<()> {
    match key {
        "ssr" => ssr.enabled = expect_bool(value, key)?,
        "ssr_intensity" => ssr.intensity = expect_number(value, key)?.clamp(0.0, 2.0),
        "ssr_max_distance" => ssr.max_distance = expect_number(value, key)?.clamp(0.1, 200.0),
        // The shader clamps its march to 4..=96 steps.
        "ssr_max_steps" => ssr.max_steps = expect_number(value, key)?.round().clamp(4.0, 96.0) as u32,
        "ssr_temporal" => ssr.temporal_enabled = expect_bool(value, key)?,
        // Materials rougher than this don't reflect at all.
        "ssr_max_roughness" => ssr.max_roughness = expect_number(value, key)?.clamp(0.01, 1.0),
        other => return Err(mlua::Error::external(format!("unknown reflection setting '{other}'"))),
    }
    Ok(())
}

pub(super) fn render_setting_to_lua(lua: &Lua, settings: &RenderSettings, key: &str) -> mlua::Result<Value> {
    Ok(match key {
        "vsync" => Value::Boolean(matches!(settings.present_mode, PresentModePreference::Vsync | PresentModePreference::Fifo)),
        "present_mode" => Value::String(lua.create_string(match settings.present_mode {
            PresentModePreference::Vsync => "vsync",
            PresentModePreference::LowLatency => "low_latency",
            PresentModePreference::Immediate => "immediate",
            PresentModePreference::Mailbox => "mailbox",
            PresentModePreference::Fifo => "fifo",
        })?),
        "anti_aliasing" => Value::String(lua.create_string(match settings.anti_aliasing_mode {
            AntiAliasingMode::Off => "off",
            AntiAliasingMode::Fxaa => "fxaa",
        })?),
        "ambient_occlusion" => Value::String(lua.create_string(match settings.ambient_occlusion_mode {
            AmbientOcclusionMode::Off => "off",
            AmbientOcclusionMode::Ssao => "ssao",
        })?),
        "ambient_fallback_scale" => Value::Number(settings.ambient_fallback_scale.into()),
        "ssao_intensity" => Value::Number(settings.ssao_intensity.into()),
        "ssao_radius" => Value::Number(settings.ssao_radius_pixels.into()),
        "ssao_samples" => Value::Integer(settings.ssao_sample_count.into()),
        "shadow_pcf_quality" => Value::Integer(settings.shadow_pcf_quality.into()),
        "shadow_map_size" => Value::Integer(settings.shadow_map_size.into()),
        "shadow_max_vertices" => Value::Integer(settings.shadow_max_vertices.into()),
        "shadow_bias" => Value::Number(settings.shadow_bias.into()),
        "baked_shadow_strength" => Value::Number(settings.baked_shadow_strength.into()),
        "toon_shading" => Value::Number(settings.toon_shading.into()),
        "toon_bands" => Value::Integer(settings.toon_bands.into()),
        "toon_softness" => Value::Number(settings.toon_softness.into()),
        "toon_rim" => Value::Number(settings.toon_rim.into()),
        "toon_shadow_tint" => {
            let tint = lua.create_table()?;
            tint.set("r", settings.toon_shadow_tint.x)?;
            tint.set("g", settings.toon_shadow_tint.y)?;
            tint.set("b", settings.toon_shadow_tint.z)?;
            Value::Table(tint)
        }
        "shadow_slope_bias" => Value::Number(settings.shadow_slope_bias.into()),
        "shadow_normal_bias" => Value::Number(settings.shadow_normal_bias.into()),
        "shadow_cascade_count" => Value::Integer(settings.shadow_cascade_count.into()),
        "shadow_max_distance" => Value::Number(settings.shadow_max_distance.into()),
        "shadow_soft_radius" => Value::Number(settings.shadow_soft_radius.into()),
        "shadow_filter" => Value::String(lua.create_string(match settings.shadow_filter_mode {
            ShadowFilterMode::Hard => "hard",
            ShadowFilterMode::Pcf => "pcf",
            ShadowFilterMode::Pcss => "pcss",
            ShadowFilterMode::EvsmBlurred => "evsm_blurred",
        })?),
        "cursor_visible" => Value::Boolean(settings.cursor_visible),
        "cursor_grab" => Value::Boolean(settings.cursor_grab),
        "draw_bounds" => Value::Boolean(settings.draw_bounds),
        "draw_names" => Value::Boolean(settings.draw_names),
        _ => Value::Nil,
    })
}

pub(super) fn set_render_setting(settings: &mut RenderSettings, key: &str, value: Value) -> mlua::Result<()> {
    match key {
        "vsync" => {
            settings.present_mode = if expect_bool(value, key)? {
                PresentModePreference::Vsync
            } else {
                PresentModePreference::LowLatency
            };
        }
        "present_mode" => {
            settings.present_mode = match expect_string(value, key)?.as_str() {
                "vsync" => PresentModePreference::Vsync,
                "low_latency" => PresentModePreference::LowLatency,
                "immediate" => PresentModePreference::Immediate,
                "mailbox" => PresentModePreference::Mailbox,
                "fifo" => PresentModePreference::Fifo,
                other => return Err(mlua::Error::external(format!("unsupported present mode '{other}'"))),
            };
        }
        "anti_aliasing" => {
            settings.anti_aliasing_mode = match expect_string(value, key)?.as_str() {
                "off" => AntiAliasingMode::Off,
                "fxaa" => AntiAliasingMode::Fxaa,
                other => return Err(mlua::Error::external(format!("unsupported anti-aliasing mode '{other}'"))),
            };
        }
        "ambient_occlusion" => {
            settings.ambient_occlusion_mode = match expect_string(value, key)?.as_str() {
                "off" => AmbientOcclusionMode::Off,
                "ssao" => AmbientOcclusionMode::Ssao,
                other => return Err(mlua::Error::external(format!("unsupported ambient-occlusion mode '{other}'"))),
            };
        }
        "ambient_fallback_scale" => {
            let scale = expect_number(value, key)?;
            if !scale.is_finite() {
                return Err(mlua::Error::external("ambient_fallback_scale must be finite"));
            }
            settings.ambient_fallback_scale = scale.clamp(0.0, 1.0);
        }
        "shadow_map_size" => settings.shadow_map_size = expect_number(value, key)?.round().clamp(128.0, 8192.0) as u32,
        // Shadow-pass vertex budget; whole meshes that don't fit are skipped.
        "shadow_max_vertices" => settings.shadow_max_vertices = expect_number(value, key)?.round().clamp(0.0, 16_000_000.0) as u32,
        "shadow_bias" => settings.shadow_bias = expect_number(value, key)?.clamp(0.0, 0.05),
        "baked_shadow_strength" => settings.baked_shadow_strength = expect_number(value, key)?.clamp(0.0, 1.0),
        "toon_shading" => settings.toon_shading = expect_number(value, key)?.clamp(0.0, 1.0),
        "toon_bands" => settings.toon_bands = expect_number(value, key)?.round().clamp(1.0, 4.0) as u32,
        "toon_softness" => settings.toon_softness = expect_number(value, key)?.clamp(0.0, 0.5),
        "toon_rim" => settings.toon_rim = expect_number(value, key)?.clamp(0.0, 4.0),
        "toon_shadow_tint" => settings.toon_shadow_tint = expect_color(value, key)?.clamp(glam::Vec3::ZERO, glam::Vec3::splat(2.0)),
        "shadow_slope_bias" => settings.shadow_slope_bias = expect_number(value, key)?.clamp(0.0, 10.0),
        "shadow_normal_bias" => settings.shadow_normal_bias = expect_number(value, key)?.clamp(0.0, 1.0),
        "ssao_intensity" => settings.ssao_intensity = expect_number(value, key)?.clamp(0.0, 4.0),
        "ssao_radius" => settings.ssao_radius_pixels = expect_number(value, key)?.clamp(1.0, 64.0),
        "ssao_samples" => settings.ssao_sample_count = expect_number(value, key)?.round().clamp(4.0, 12.0) as u32,
        "shadow_pcf_quality" => settings.shadow_pcf_quality = expect_number(value, key)?.round().clamp(1.0, 3.0) as u32,
        "shadow_cascade_count" => {
            let count = expect_number(value, key)?;
            if !count.is_finite() {
                return Err(mlua::Error::external("shadow_cascade_count must be finite"));
            }
            settings.shadow_cascade_count = count.round().clamp(1.0, 4.0) as u32;
        }
        "shadow_max_distance" => settings.shadow_max_distance = expect_number(value, key)?.clamp(0.0, 20_000.0),
        "shadow_soft_radius" => settings.shadow_soft_radius = expect_number(value, key)?.clamp(0.0, 32.0),
        "shadow_filter" => {
            settings.shadow_filter_mode = match expect_string(value, key)?.as_str() {
                "hard" => ShadowFilterMode::Hard,
                "pcf" => ShadowFilterMode::Pcf,
                "pcss" => ShadowFilterMode::Pcss,
                "evsm_blurred" => ShadowFilterMode::EvsmBlurred,
                other => return Err(mlua::Error::external(format!("unsupported shadow filter '{other}'"))),
            };
        }
        "cursor_visible" => settings.cursor_visible = expect_bool(value, key)?,
        "cursor_grab" => settings.cursor_grab = expect_bool(value, key)?,
        "draw_bounds" => settings.draw_bounds = expect_bool(value, key)?,
        "draw_names" => settings.draw_names = expect_bool(value, key)?,
        other => return Err(mlua::Error::external(format!("unknown render setting '{other}'"))),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn post_processing_keys_round_trip_and_clamp() {
        let lua = Lua::new();
        let mut post = PostProcessing::default();
        set_post_setting(&mut post, "bloom", Value::Boolean(true)).unwrap();
        set_post_setting(&mut post, "bloom_intensity", Value::Number(9.0)).unwrap();
        set_post_setting(&mut post, "tone_mapper", Value::String(lua.create_string("neutral").unwrap())).unwrap();
        assert!(post.bloom.enabled);
        assert_eq!(post.bloom.intensity, 4.0, "intensity is clamped");
        assert!(matches!(post.tone_mapper, ToneMapper::Neutral));
        assert!(matches!(post_setting_to_lua(&lua, &post, "bloom").unwrap(), Value::Boolean(true)));
        assert!(set_post_setting(&mut post, "tone_mapper", Value::String(lua.create_string("filmic").unwrap())).is_err());
        for key in POST_KEYS {
            let value = post_setting_to_lua(&lua, &post, key).unwrap();
            assert!(!matches!(value, Value::Nil), "{key} can't be read");
            set_post_setting(&mut post, key, value).unwrap();
        }
    }

    #[test]
    fn reflection_keys_round_trip_and_clamp() {
        let mut ssr = ScreenSpaceReflections::default();
        set_ssr_setting(&mut ssr, "ssr", Value::Boolean(true)).unwrap();
        set_ssr_setting(&mut ssr, "ssr_max_steps", Value::Integer(500)).unwrap();
        set_ssr_setting(&mut ssr, "ssr_temporal", Value::Boolean(false)).unwrap();
        set_ssr_setting(&mut ssr, "ssr_max_roughness", Value::Number(4.0)).unwrap();
        assert!(ssr.enabled && !ssr.temporal_enabled);
        assert_eq!(ssr.max_roughness, 1.0, "roughness is clamped");
        assert_eq!(ssr.max_steps, 96);
        assert!(set_ssr_setting(&mut ssr, "ssr_colour", Value::Boolean(true)).is_err());
        assert!(SSR_KEYS.iter().all(|key| !matches!(ssr_setting_to_lua(&ssr, key), Value::Nil)));
    }

    #[test]
    fn ssao_and_pcf_keys_are_clamped_to_the_backend_range() {
        let mut settings = RenderSettings::default();
        set_render_setting(&mut settings, "ssao_samples", Value::Integer(40)).unwrap();
        set_render_setting(&mut settings, "shadow_pcf_quality", Value::Integer(0)).unwrap();
        assert_eq!((settings.ssao_sample_count, settings.shadow_pcf_quality), (12, 1));
        set_render_setting(&mut settings, "shadow_max_vertices", Value::Number(250_000.4)).unwrap();
        assert_eq!(settings.shadow_max_vertices, 250_000);
        set_render_setting(&mut settings, "baked_shadow_strength", Value::Number(3.0)).unwrap();
        set_render_setting(&mut settings, "shadow_bias", Value::Number(0.0004)).unwrap();
        assert_eq!((settings.baked_shadow_strength, settings.shadow_bias), (1.0, 0.0004));
        set_render_setting(&mut settings, "toon_bands", Value::Integer(9)).unwrap();
        assert_eq!(settings.toon_bands, 4);
    }

    #[test]
    fn toon_tint_and_outline_keys_round_trip() {
        let lua = Lua::new();
        let mut settings = RenderSettings::default();
        let tint: Table = lua.load("return { .9, .8, .6, r = .7 }").eval().unwrap();
        set_render_setting(&mut settings, "toon_shadow_tint", Value::Table(tint)).unwrap();
        assert_eq!(settings.toon_shadow_tint, glam::Vec3::new(0.7, 0.8, 0.6), "named channels win");
        assert!(set_render_setting(&mut settings, "toon_shadow_tint", Value::Number(1.0)).is_err());
        let mut outlines = ScreenSpaceOutlines::default();
        set_outline_setting(&mut outlines, "outline", Value::Boolean(true)).unwrap();
        set_outline_setting(&mut outlines, "outline_thickness", Value::Number(20.0)).unwrap();
        assert!(outlines.enabled && outlines.thickness == 6.0);
        assert!(set_outline_setting(&mut outlines, "outline_colour", Value::Boolean(true)).is_err());
        assert!(OUTLINE_KEYS.iter().all(|key| !matches!(outline_setting_to_lua(&outlines, key), Value::Nil)));
    }
}

#[cfg(not(feature = "raytracing"))]
fn ray_tracing_switch(_: &vetrace_core::Engine, _: &str) -> bool { false }

#[cfg(not(feature = "raytracing"))]
fn set_ray_tracing_switch(_: &mut vetrace_core::Engine, _: &str, _: bool) {}
