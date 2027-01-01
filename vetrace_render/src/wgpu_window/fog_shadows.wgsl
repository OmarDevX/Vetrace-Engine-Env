// The light that falls into fog in the normal renderer, where only the sun has shadows.

const FOG_LOOKS: u32 = 4u;

fn sun_reaches(position: vec3<f32>) -> f32 {
    if (vetrace_custom.shadow_params.x < 0.5) { return 1.0; }
    let cascade = choose_shadow_cascade(position);
    if (cascade < 0) { return 1.0; }
    let clip = vetrace_custom.shadow_cascade_view_proj[cascade] * vec4<f32>(position, 1.0);
    let place = clip.xyz / clip.w;
    let uv = place.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || place.z < 0.0 || place.z > 1.0) { return 1.0; }
    return shadow_compare(cascade, uv, place.z - vetrace_custom.shadow_params.z, vec2<f32>(0.0));
}

@compute @workgroup_size(4, 4, 4)
fn light_fog(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= FOG_CELLS)) { return; }
    var light = vec3<f32>(0.0);
    for (var look = 0u; look < FOG_LOOKS; look++) {
        // Spread over the cell by the golden ratio and its like in three dimensions.
        let position = fog_position(vec3<f32>(id) + fract(fog.jitter.xyz + f32(look) * vec3<f32>(0.8191725, 0.6710436, 0.5497005)));
        let v = normalize(position - fog.camera_position.xyz);
        light += fog.sun.w + fog.sun.rgb * fog_turns(v, fog.to_sun.xyz) * sun_reaches(position);
        for (var i = 0; i < i32(vetrace_custom.light_counts.y); i++) {
            let lamp = vetrace_custom.point_lights[i];
            let color = vetrace_custom.point_colors_ranges[i];
            let to_lamp = lamp.xyz - position;
            let distance = length(to_lamp);
            light += color.rgb * lamp.w * range_attenuation(distance, color.w) * fog_turns(v, to_lamp / distance) / max(distance * distance, 0.04);
        }
        for (var i = 0; i < i32(vetrace_custom.light_counts.z); i++) {
            let lamp = vetrace_custom.spot_lights[i];
            let aim = vetrace_custom.spot_dirs_ranges[i];
            let color = vetrace_custom.spot_colors_inner[i];
            let to_lamp = lamp.xyz - position;
            let distance = length(to_lamp);
            let outer = vetrace_custom.spot_params[i].x;
            let cone = clamp((dot(-to_lamp / distance, aim.xyz) - outer) / max(color.w - outer, 0.001), 0.0, 1.0);
            light += color.rgb * lamp.w * range_attenuation(distance, aim.w) * cone * cone * fog_turns(v, to_lamp / distance) / max(distance * distance, 0.04);
        }
    }
    let past = fog_past(id, FOG_NO_WALL);
    keep_fog_light(id, past, light / f32(FOG_LOOKS), 1.0);
    keep_soft_fog_light(id, past, vec3<f32>(0.0), 1.0, FOG_NO_WALL);
}
