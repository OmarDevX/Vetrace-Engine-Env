// Paired offsets for the 4/8/12-tap tiers. Keep the footprint fixed in
// shadow-map space: hashing receiver depth rotated it between neighbors and
// made penumbra grain change as the camera moved.
fn shadow_poisson_offset(index: i32) -> vec2<f32> {
    let pair = index / 2;
    var offset = vec2<f32>( 0.36,  0.18);
    if (pair == 1) { offset = vec2<f32>(-0.38,  0.80); }
    if (pair == 2) { offset = vec2<f32>( 0.78,  0.55); }
    if (pair == 3) { offset = vec2<f32>( 0.40, -0.41); }
    if (pair == 4) { offset = vec2<f32>( 0.79, -0.28); }
    if (pair == 5) { offset = vec2<f32>( 0.09,  0.92); }
    return select(offset, -offset, index % 2 == 1);
}

fn shadow_compare(cascade_index: i32, uv: vec2<f32>, depth: f32, offset_texels: vec2<f32>) -> f32 {
    let texel = 1.0 / max(vetrace_custom.shadow_params.y, 1.0);
    // Shadow filtering is driven by per-fragment normals, cascade selection, and
    // adaptive filter radii. Use the explicit-level comparison builtin so the
    // sample remains valid in non-uniform fragment control flow on WebGPU.
    return textureSampleCompareLevel(directional_shadow_map, directional_shadow_sampler, uv + offset_texels * texel, cascade_index, depth);
}

fn shadow_depth_load(cascade_index: i32, uv: vec2<f32>, offset_texels: vec2<i32>) -> f32 {
    let dims_u = textureDimensions(directional_shadow_map);
    let dims = vec2<i32>(i32(dims_u.x), i32(dims_u.y));
    let safe_uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(0.999999));
    let base = vec2<i32>(safe_uv * vec2<f32>(f32(dims.x), f32(dims.y)));
    let coord = clamp(base + offset_texels, vec2<i32>(0), dims - vec2<i32>(1));
    return textureLoad(directional_shadow_map, coord, cascade_index, 0);
}

fn shadow_pcf(cascade_index: i32, uv: vec2<f32>, depth: f32, radius_texels: f32) -> f32 {
    let radius = max(radius_texels, 0.0);
    if (radius < 0.25) {
        return shadow_compare(cascade_index, uv, depth, vec2<f32>(0.0));
    }

    // Use the same centered footprint as the PCSS blocker search.
    let tap_count = shadow_sample_count();
    var sum = shadow_compare(cascade_index, uv, depth, vec2<f32>(0.0));
    var count = 1.0;
    for (var i: i32 = 0; i < 12; i = i + 1) {
        if (i < tap_count) {
            let offset = shadow_poisson_offset(i) * radius;
            sum = sum + shadow_compare(cascade_index, uv, depth, offset);
            count = count + 1.0;
        }
    }
    return sum / count;
}

fn average_blocker_depth(cascade_index: i32, uv: vec2<f32>, receiver_depth: f32, search_radius_texels: f32) -> vec2<f32> {
    let radius = clamp(search_radius_texels, 1.0, 5.0);
    let tap_count = min(shadow_sample_count(), 8);
    var blocker_sum = 0.0;
    var blocker_count = 0.0;

    let center_blocker = shadow_depth_load(cascade_index, uv, vec2<i32>(0, 0));
    if (center_blocker < receiver_depth) {
        blocker_sum = blocker_sum + center_blocker;
        blocker_count = blocker_count + 1.0;
    }

    for (var i: i32 = 0; i < 12; i = i + 1) {
        if (i < tap_count) {
            let offset_f = round(shadow_poisson_offset(i) * radius);
            let offset_i = vec2<i32>(i32(offset_f.x), i32(offset_f.y));
            let blocker = shadow_depth_load(cascade_index, uv, offset_i);
            if (blocker < receiver_depth) {
                blocker_sum = blocker_sum + blocker;
                blocker_count = blocker_count + 1.0;
            }
        }
    }
    if (blocker_count <= 0.0) {
        return vec2<f32>(0.0, 0.0);
    }
    return vec2<f32>(blocker_sum / blocker_count, blocker_count);
}

fn reduce_light_bleeding(p: f32, amount: f32) -> f32 {
    return clamp((p - amount) / max(1.0 - amount, 0.0001), 0.0, 1.0);
}

fn chebyshev_upper_bound(moments: vec2<f32>, receiver: f32) -> f32 {
    if (receiver <= moments.x) {
        return 1.0;
    }
    let variance = max(moments.y - moments.x * moments.x, 0.00002);
    let d = receiver - moments.x;
    return clamp(variance / (variance + d * d), 0.0, 1.0);
}

fn shadow_evsm_blurred(cascade_index: i32, uv: vec2<f32>, receiver_depth: f32, radius_texels: f32) -> f32 {
    // Full EVSM path: the depth array was converted to exponential moments and
    // blurred with horizontal + vertical passes before the scene pass. Sampling
    // here is one moment lookup plus Chebyshev evaluation, not a wide per-pixel
    // PCF loop.
    let dims_u = textureDimensions(directional_evsm_moments);
    let dims = vec2<i32>(i32(dims_u.x), i32(dims_u.y));
    let safe_uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(0.999999));
    let coord = clamp(vec2<i32>(safe_uv * vec2<f32>(f32(dims.x), f32(dims.y))), vec2<i32>(0), dims - vec2<i32>(1));
    let moments = textureLoad(directional_evsm_moments, coord, cascade_index, 0);
    let exponent = clamp(vetrace_custom.shadow_bias_extra.w, 1.0, 5.5);
    let d = clamp(receiver_depth, 0.0, 1.0);
    let positive_receiver = exp(clamp(exponent * d, -5.5, 5.5));
    let negative_receiver = -exp(clamp(-exponent * d, -5.5, 5.5));
    let positive_visibility = chebyshev_upper_bound(moments.xy, positive_receiver);
    let negative_visibility = chebyshev_upper_bound(moments.zw, negative_receiver);
    let visibility = min(positive_visibility, negative_visibility);
    return reduce_light_bleeding(visibility, 0.18);
}

fn sample_directional_shadow(world_position: vec3<f32>, normal: vec3<f32>) -> f32 {
    if (vetrace_custom.shadow_params.x < 0.5) {
        return 1.0;
    }
    let cascade_index = choose_shadow_cascade(world_position);
    if (cascade_index < 0) {
        return 1.0;
    }

    // Look from a little above the surface, or it shadows itself: by more where the
    // light grazes it, and in far cascades, whose texels cover more ground.
    let cascade = vetrace_custom.shadow_cascade_view_proj[cascade_index];
    let across = length(vec3<f32>(cascade[0].x, cascade[1].x, cascade[2].x));
    let texel = 2.0 / max(across * vetrace_custom.shadow_params.y, 0.0001);
    let facing = clamp(dot(normalize(normal), normalize(-vetrace_custom.directional_lights[0].xyz)), 0.0, 1.0);
    let normal_bias = max(vetrace_custom.shadow_bias_extra.y, texel * 2.0 * sqrt(1.0 - facing * facing));
    let biased_position = world_position + normalize(normal) * normal_bias;
    let clip = cascade * vec4<f32>(biased_position, 1.0);
    if (abs(clip.w) < 0.00001) {
        return 1.0;
    }
    let ndc = clip.xyz / clip.w;
    let uv = ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }

    let slope = 1.0 - facing;
    let base_bias = max(vetrace_custom.shadow_params.z, 0.0);
    let slope_bias = max(vetrace_custom.shadow_bias_extra.x, 0.0);
    let depth = ndc.z - base_bias * (1.0 + slope_bias * slope);
    let mode = shadow_filter_mode();

    if (mode <= 0) {
        return shadow_compare(cascade_index, uv, depth, vec2<f32>(0.0));
    }

    let soft_radius = max(vetrace_custom.shadow_params.w, 0.0);
    if (mode == 3 && cascade_index > 0) {
        return shadow_evsm_blurred(cascade_index, uv, depth, max(soft_radius, vetrace_custom.shadow_bias_extra.z));
    }

    if (soft_radius < 0.25) {
        return shadow_compare(cascade_index, uv, depth, vec2<f32>(0.0));
    }

    var filter_radius = soft_radius;
    if (mode == 2) {
        let blocker = average_blocker_depth(cascade_index, uv, depth, max(soft_radius, 1.0) * 1.5);
        if (blocker.y > 0.0) {
            let penumbra = clamp((depth - blocker.x) * vetrace_custom.shadow_params.y * max(vetrace_custom.shadow_extra.w, 0.0), soft_radius, max(soft_radius, 1.0) * 9.0);
            filter_radius = penumbra;
        }
    }
    return shadow_pcf(cascade_index, uv, depth, filter_radius);
}


fn henyey_greenstein_phase(cos_theta: f32, anisotropy: f32) -> f32 {
    let g = clamp(anisotropy, -0.95, 0.95);
