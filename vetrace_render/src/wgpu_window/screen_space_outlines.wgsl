// Screen-space ink outlines for stylized rendering. Silhouettes come from
// depth jumps, creases from the renderer surface buffer's normals (binding 5).
struct CustomPostProcessUniform {
    p0: vec4<f32>, // thickness px @720p, darkness, saturation, enabled
    p1: vec4<f32>, // depth threshold, normal threshold, fade start, fade end
    p2: vec4<f32>,
    p3: vec4<f32>,
    p4: vec4<f32>,
    p5: vec4<f32>,
    p6: vec4<f32>,
    p7: vec4<f32>,
    screen_time: vec4<f32>,
    info: vec4<f32>, // param count, input mode, history valid, surface buffer valid
    view_proj: mat4x4<f32>,
    inverse_view_proj: mat4x4<f32>,
    camera_position: vec4<f32>,
    camera_forward: vec4<f32>,
    previous_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var scene_color: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;
@group(0) @binding(2) var scene_depth: texture_depth_2d;
@group(0) @binding(3) var<uniform> post: CustomPostProcessUniform;
@group(0) @binding(4) var history_color: texture_2d<f32>;
// Renderer surface buffer: xy octahedral world normal, z roughness, w metallic.
@group(0) @binding(5) var surface_buffer: texture_2d<f32>;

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

fn dimensions_i() -> vec2<i32> { return vec2<i32>(textureDimensions(scene_depth)); }
fn clamp_pixel(pixel: vec2<i32>) -> vec2<i32> {
    return clamp(pixel, vec2<i32>(0), dimensions_i() - vec2<i32>(1));
}
fn depth_at(pixel: vec2<i32>) -> f32 { return textureLoad(scene_depth, clamp_pixel(pixel), 0); }

fn world_from_depth(pixel: vec2<i32>, depth: f32) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(scene_depth));
    let uv = (vec2<f32>(clamp_pixel(pixel)) + vec2<f32>(0.5)) / dims;
    let clip = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), depth, 1.0);
    let world = post.inverse_view_proj * clip;
    let safe_w = select(1.0e-6, world.w, abs(world.w) > 1.0e-6);
    return world.xyz / safe_w;
}


fn octahedral_decode(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0) {
        let s = select(vec2<f32>(-1.0), vec2<f32>(1.0), n.xy >= vec2<f32>(0.0));
        n = vec3<f32>((vec2<f32>(1.0) - abs(n.yx)) * s, n.z);
    }
    return normalize(n);
}

const SKY_DISTANCE: f32 = 1.0e6;

// Distance from the camera to the surface at this pixel (sky: very far).
fn view_distance(pixel: vec2<i32>) -> f32 {
    let depth = depth_at(pixel);
    if (depth >= 0.9999) { return SKY_DISTANCE; }
    return length(world_from_depth(pixel, depth) - post.camera_position.xyz);
}

fn normal_at(pixel: vec2<i32>) -> vec3<f32> {
    return octahedral_decode(textureLoad(surface_buffer, clamp_pixel(pixel), 0).xy);
}

// Edge strength between the centre pixel and one neighbour. Silhouettes are
// drawn only on the nearer side, so the line hugs the object in front.
fn edge_with(center: vec2<i32>, center_distance: f32, center_normal: vec3<f32>, offset: vec2<i32>, has_normals: bool) -> f32 {
    let other = center + offset;
    let other_distance = view_distance(other);
    var edge = 0.0;
    if (center_distance < other_distance) {
        let jump = (other_distance - center_distance) / max(center_distance, 0.001);
        let threshold = post.p1.x;
        edge = smoothstep(threshold, threshold * 2.0, jump);
    }
    if (has_normals && other_distance < SKY_DISTANCE) {
        let bend = 1.0 - dot(center_normal, normal_at(other));
        let threshold = post.p1.y;
        edge = max(edge, smoothstep(threshold, threshold * 1.6, bend) * 0.85);
    }
    return edge;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let base = textureSample(scene_color, scene_sampler, input.uv);
    if (post.p0.w < 0.5) { return base; }

    let dims = vec2<f32>(textureDimensions(scene_depth));
    let pixel = clamp_pixel(vec2<i32>(input.uv * dims));
    let center_distance = view_distance(pixel);
    if (center_distance >= SKY_DISTANCE) { return base; }

    let has_normals = post.info.w > 0.5;
    var center_normal = vec3<f32>(0.0, 1.0, 0.0);
    if (has_normals) { center_normal = normal_at(pixel); }

    let reach = max(i32(round(post.p0.x * dims.y / 720.0)), 1);
    var edge = 0.0;
    edge = max(edge, edge_with(pixel, center_distance, center_normal, vec2<i32>(reach, 0), has_normals));
    edge = max(edge, edge_with(pixel, center_distance, center_normal, vec2<i32>(-reach, 0), has_normals));
    edge = max(edge, edge_with(pixel, center_distance, center_normal, vec2<i32>(0, reach), has_normals));
    edge = max(edge, edge_with(pixel, center_distance, center_normal, vec2<i32>(0, -reach), has_normals));

    let fade = 1.0 - smoothstep(post.p1.z, post.p1.w, center_distance);
    let strength = clamp(edge * fade, 0.0, 1.0);
    if (strength <= 0.001) { return base; }

    // Ink colour: the surface's own colour, more saturated and darker.
    let luma = dot(base.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let saturated = max(mix(vec3<f32>(luma), base.rgb, 1.0 + post.p0.z), vec3<f32>(0.0));
    let ink = saturated * (1.0 - clamp(post.p0.y, 0.0, 1.0));
    return vec4<f32>(mix(base.rgb, ink, strength), base.a);
}
