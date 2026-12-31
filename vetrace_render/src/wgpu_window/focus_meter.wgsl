// Measures how far away the things in the middle of the picture are, for auto focus. Each
// pixel drawn is one place in a small disc there.

struct Meter {
    near: f32,
    far: f32,
    count: f32,
    // Radius of the disc, as a part of the height.
    radius: f32,
    // Edges of what shows the scene, as parts of the picture.
    area: vec4<f32>,
};

@group(0) @binding(0) var scene_depth: texture_depth_2d;
@group(0) @binding(1) var<uniform> meter: Meter;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) f32 {
    let size = vec2<f32>(textureDimensions(scene_depth));
    let shown = (meter.area.zw - meter.area.xy) * size;
    // A spiral that covers the disc evenly.
    let angle = position.x * 2.3999632;
    let offset = vec2<f32>(cos(angle), sin(angle)) * sqrt(position.x / meter.count) * meter.radius * shown.y;
    let at = (meter.area.xy + meter.area.zw) * 0.5 * size + offset;
    let depth = textureLoad(scene_depth, clamp(vec2<i32>(at), vec2<i32>(0), vec2<i32>(size) - 1), 0);
    return meter.near * meter.far / max(meter.far - depth * (meter.far - meter.near), 0.0001);
}
