// Glow around bright things. What is brighter than the threshold is made smaller step by
// step, which blurs it more and more, and the sizes are added up on the way back.
// p0: threshold, intensity, radius in pixels

fn glow_at(uv: vec2<f32>) -> vec3<f32> { return textureSampleLevel(scene_color, scene_sampler, uv, 0.0).rgb; }

// Light above the threshold, where 1 is about as bright as white paper. Tiny spots of
// extreme brightness count less, or they would flicker as they move.
fn bright_at(uv: vec2<f32>) -> vec3<f32> {
    let light = glow_at(uv);
    let brightness = dot(light, vec3<f32>(0.2126, 0.7152, 0.0722));
    let over = max(brightness - max(post.p0.x, 0.0), 0.0);
    return light * over / (max(brightness, 0.0001) * (1.0 + 0.1 * over));
}

// 13 samples in overlapping boxes, which hides the steps between pixels.
@fragment
fn fs_first(input: VsOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(scene_color));
    var sum = bright_at(input.uv) * 0.125;
    for (var i = 0u; i < 4u; i++) {
        let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
        let side = select(vec2<f32>(0.0, corner.x), vec2<f32>(corner.x, 0.0), i < 2u);
        sum += bright_at(input.uv + corner * texel) * 0.125;
        sum += bright_at(input.uv + corner * 2.0 * texel) * 0.03125;
        sum += bright_at(input.uv + side * 2.0 * texel) * 0.0625;
    }
    return vec4<f32>(sum, 1.0);
}

@fragment
fn fs_smaller(input: VsOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(scene_color));
    var sum = glow_at(input.uv) * 0.125;
    for (var i = 0u; i < 4u; i++) {
        let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
        let side = select(vec2<f32>(0.0, corner.x), vec2<f32>(corner.x, 0.0), i < 2u);
        sum += glow_at(input.uv + corner * texel) * 0.125;
        sum += glow_at(input.uv + corner * 2.0 * texel) * 0.03125;
        sum += glow_at(input.uv + side * 2.0 * texel) * 0.0625;
    }
    return vec4<f32>(sum, 1.0);
}

// The next smaller size, or everything that was added up, blurred to hide its pixels.
fn smaller_sizes(uv: vec2<f32>) -> vec3<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(history_color));
    var sum = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let weight = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            sum += textureSampleLevel(history_color, scene_sampler, uv + vec2<f32>(f32(x), f32(y)) * texel, 0.0).rgb * weight;
        }
    }
    return sum;
}

// How much a size counts. 0 is half the size of the picture, 1 a quarter, and so on.
fn size_weight(size: f32) -> f32 {
    return clamp(log2(max(post.p0.z, 0.5) * 1.5) - size, 0.0, 1.0) + select(0.0, 0.001, size == 0.0);
}

@fragment
fn fs_add(input: VsOut) -> @location(0) vec4<f32> {
    let size = round(log2(post.screen_time.y / f32(textureDimensions(scene_color).y))) - 1.0;
    return vec4<f32>(glow_at(input.uv) * size_weight(size) + smaller_sizes(input.uv), 1.0);
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let light = textureSampleLevel(scene_color, scene_sampler, input.uv, 0.0);
    var weight = 0.0;
    for (var size = 0; size < 6; size++) { weight += size_weight(f32(size)); }
    return vec4<f32>(light.rgb + smaller_sizes(input.uv) * max(post.p0.y, 0.0) / weight, light.a);
}
