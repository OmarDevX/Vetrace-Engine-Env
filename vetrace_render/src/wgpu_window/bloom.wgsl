// Generic compact single-pass bloom. Bright neighbourhoods are gathered on a
// rotated spiral and added back to the already tone-mapped scene.
struct CustomPostProcessUniform {
    p0: vec4<f32>, // threshold, intensity, radius pixels, enabled
    p1: vec4<f32>,
    p2: vec4<f32>,
    p3: vec4<f32>,
    p4: vec4<f32>,
    p5: vec4<f32>,
    p6: vec4<f32>,
    p7: vec4<f32>,
    screen_time: vec4<f32>,
    info: vec4<f32>,
};

@group(0) @binding(0) var scene_color: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;
@group(0) @binding(2) var scene_depth: texture_depth_2d;
@group(0) @binding(3) var<uniform> post: CustomPostProcessUniform;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn fullscreen_triangle_position(vertex_index: u32) -> vec2<f32> {
    var p = vec2<f32>(-1.0, -3.0);
    if (vertex_index == 1u) { p = vec2<f32>(3.0, 1.0); }
    if (vertex_index == 2u) { p = vec2<f32>(-1.0, 1.0); }
    return p;
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VsOut {
    var out: VsOut;
    let p = fullscreen_triangle_position(vertex_index);
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.uv = p * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
    return out;
}

fn luminance(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn bright_sample(uv: vec2<f32>, threshold: f32) -> vec3<f32> {
    let color = textureSampleLevel(scene_color, scene_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    let upper_threshold = max(threshold + 0.001, min(threshold + 0.28, 1.0));
    let amount = smoothstep(threshold, upper_threshold, luminance(color));
    return color * amount;
}

// Interleaved gradient noise: a cheap per-pixel angle that hides the
// pattern of a fixed tap set.
fn pixel_noise(position: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(position, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let center = textureSample(scene_color, scene_sampler, input.uv);
    if (post.p0.w < 0.5) {
        return center;
    }
    let threshold = clamp(post.p0.x, 0.0, 1.0);
    let intensity = max(post.p0.y, 0.0);
    let radius = max(post.p0.z, 0.5);
    let texel = 1.0 / max(vec2<f32>(textureDimensions(scene_color)), vec2<f32>(1.0));

    // Gather bright neighbours on a Vogel (golden-angle) spiral reaching
    // about five radii, rotated per pixel and weighted by a Gaussian, so the
    // glow falls off smoothly instead of leaving copies of bright shapes.
    let reach = radius * 5.0;
    let sigma = reach * 0.45;
    let spin = pixel_noise(input.position.xy) * 6.2831853;
    var glow = bright_sample(input.uv, threshold);
    var weight = 1.0;
    for (var i: i32 = 0; i < 24; i = i + 1) {
        let t = (f32(i) + 0.5) / 24.0;
        let r = sqrt(t) * reach;
        let angle = f32(i) * 2.3999632 + spin;
        let offset = vec2<f32>(cos(angle), sin(angle)) * r * texel;
        let w = exp(-(r * r) / (2.0 * sigma * sigma));
        glow += bright_sample(input.uv + offset, threshold) * w;
        weight += w;
    }
    glow /= max(weight, 1.0e-5);
    return vec4<f32>(center.rgb + glow * intensity, center.a);
}
