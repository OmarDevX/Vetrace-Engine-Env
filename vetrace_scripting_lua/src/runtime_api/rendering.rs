use super::*;

pub(super) fn install_rendering_api(lua: &Lua, env: &Table) -> mlua::Result<()> {
    let rendering = lua.create_table()?;
    rendering.set("get", lua.create_function(|lua, key: String| {
        with_context(|engine, _, _, _, _, _| {
            if POST_KEYS.contains(&key.as_str()) {
                let post = engine.get_resource::<PostProcessing>().cloned().unwrap_or_default();
                return post_setting_to_lua(lua, &post, &key);
            }
            if SSR_KEYS.contains(&key.as_str()) {
                let ssr = engine.get_resource::<ScreenSpaceReflections>().cloned().unwrap_or_default();
                return Ok(ssr_setting_to_lua(&ssr, &key));
            }
            let settings = engine.get_resource::<RenderSettings>().cloned().unwrap_or_default();
            render_setting_to_lua(lua, &settings, &key)
        })
    })?)?;
    rendering.set("set", lua.create_function(|_, (key, value): (String, Value)| {
        with_context(|engine, _, _, _, _, _| {
            if POST_KEYS.contains(&key.as_str()) {
                if engine.get_resource::<PostProcessing>().is_none() {
                    engine.insert_resource(PostProcessing::default());
                }
                let post = engine.get_resource_mut::<PostProcessing>()
                    .ok_or_else(|| mlua::Error::external("post-processing settings are unavailable"))?;
                return set_post_setting(post, &key, value);
            }
            if SSR_KEYS.contains(&key.as_str()) {
                if engine.get_resource::<ScreenSpaceReflections>().is_none() {
                    engine.insert_resource(ScreenSpaceReflections::default());
                }
                let ssr = engine.get_resource_mut::<ScreenSpaceReflections>()
                    .ok_or_else(|| mlua::Error::external("screen-space reflections are unavailable"))?;
                return set_ssr_setting(ssr, &key, value);
            }
            let settings = engine
                .get_resource_mut::<RenderSettings>()
                .ok_or_else(|| mlua::Error::external("render settings are unavailable"))?;
            set_render_setting(settings, &key, value)
        })
    })?)?;
    env.set("Rendering", rendering)
}

/// Keys that live on the `PostProcessing` resource rather than `RenderSettings`.
pub(super) const POST_KEYS: &[&str] = &[
    "bloom", "bloom_threshold", "bloom_intensity", "bloom_radius", "exposure", "tone_mapper",
];

pub(super) fn post_setting_to_lua(lua: &Lua, post: &PostProcessing, key: &str) -> mlua::Result<Value> {
    Ok(match key {
        "bloom" => Value::Boolean(post.bloom.enabled),
        "bloom_threshold" => Value::Number(post.bloom.threshold.into()),
        "bloom_intensity" => Value::Number(post.bloom.intensity.into()),
        "bloom_radius" => Value::Number(post.bloom.radius.into()),
        "exposure" => Value::Number(post.exposure.into()),
        "tone_mapper" => Value::String(lua.create_string(match post.tone_mapper {
            ToneMapper::Off => "off",
            ToneMapper::Aces => "aces",
            ToneMapper::Neutral => "neutral",
            ToneMapper::Reinhard => "reinhard",
        })?),
        _ => Value::Nil,
    })
}

pub(super) fn set_post_setting(post: &mut PostProcessing, key: &str, value: Value) -> mlua::Result<()> {
    match key {
        "bloom" => post.bloom.enabled = expect_bool(value, key)?,
        "bloom_threshold" => post.bloom.threshold = expect_number(value, key)?.clamp(0.0, 4.0),
        "bloom_intensity" => post.bloom.intensity = expect_number(value, key)?.clamp(0.0, 4.0),
        "bloom_radius" => post.bloom.radius = expect_number(value, key)?.clamp(0.5, 32.0),
        "exposure" => post.exposure = expect_number(value, key)?.clamp(0.05, 8.0),
        "tone_mapper" => {
            post.tone_mapper = match expect_string(value, key)?.as_str() {
                "off" => ToneMapper::Off,
                "aces" => ToneMapper::Aces,
                "neutral" => ToneMapper::Neutral,
                "reinhard" => ToneMapper::Reinhard,
                other => return Err(mlua::Error::external(format!("unsupported tone mapper '{other}'"))),
            }
        }
        other => return Err(mlua::Error::external(format!("unknown post-processing setting '{other}'"))),
    }
    Ok(())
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
        assert!(POST_KEYS.iter().all(|key| !matches!(post_setting_to_lua(&lua, &post, key).unwrap(), Value::Nil)));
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
    }
}
