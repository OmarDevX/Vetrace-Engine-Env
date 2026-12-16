use super::*;

pub(super) fn install_rendering_api(lua: &Lua, env: &Table) -> mlua::Result<()> {
    let rendering = lua.create_table()?;
    rendering.set("get", lua.create_function(|lua, key: String| {
        with_context(|engine, _, _, _, _, _| {
            if POST_KEYS.contains(&key.as_str()) {
                let post = engine.get_resource::<PostProcessing>().cloned().unwrap_or_default();
                return post_setting_to_lua(lua, &post, &key);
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
    fn ssao_and_pcf_keys_are_clamped_to_the_backend_range() {
        let mut settings = RenderSettings::default();
        set_render_setting(&mut settings, "ssao_samples", Value::Integer(40)).unwrap();
        set_render_setting(&mut settings, "shadow_pcf_quality", Value::Integer(0)).unwrap();
        assert_eq!((settings.ssao_sample_count, settings.shadow_pcf_quality), (12, 1));
    }
}
