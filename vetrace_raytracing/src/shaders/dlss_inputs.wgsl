// Turns the G-buffer and this frame's samples into the textures DLSS Ray
// Reconstruction reads. Guides follow its Integration Guide, section 3.4.

struct Params {
    view_proj: mat4x4<f32>,
    previous_view_proj: mat4x4<f32>,
    camera_position: vec4<f32>,
    // A point at view depth z behind normalized device coordinates (x, y) is
    // camera + z * (forward + x * right + y * up).
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    size: vec2<u32>,
    jitter: vec2<f32>,
};

struct GBuffer {
    normal: u32,
    depth: f32,
    albedo_roughness: u32,
    object_id: u32,
    motion: vec2<f32>,
    previous_depth: f32,
    specular_f0: u32,
};

struct Signals {
    diffuse: vec4<f32>,
    specular: vec4<f32>,
    emission: vec4<f32>,
};

const ID_FLAGS: u32 = 0xc0000000u;
// Depth of the sky.
const FAR: f32 = 60000.0;

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> gbuffer: array<GBuffer>;
@group(0) @binding(2) var<storage, read> signals: array<Signals>;
@group(0) @binding(3) var<storage, read> accumulation: array<vec4<f32>>;

@group(1) @binding(0) var color_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(1) var diffuse_out: texture_storage_2d<rgba8unorm, write>;
@group(1) @binding(2) var specular_out: texture_storage_2d<rgba8unorm, write>;
@group(1) @binding(3) var normal_out: texture_storage_2d<rgba16float, write>;

@group(2) @binding(0) var depth_out: texture_storage_2d<r32float, write>;
@group(2) @binding(1) var motion_out: texture_storage_2d<rg32float, write>;
@group(2) @binding(2) var specular_motion_out: texture_storage_2d<rg32float, write>;

fn index_of(p: vec2<i32>) -> u32 {
    return u32(p.y) * params.size.x + u32(p.x);
}

fn on_screen(p: vec2<i32>) -> bool {
    return all(p >= vec2<i32>(0)) && all(p < vec2<i32>(params.size));
}

fn octahedral_decode(packed: u32) -> vec3<f32> {
    let e = unpack2x16snorm(packed);
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

fn world_position(p: vec2<i32>, depth: f32) -> vec3<f32> {
    let pixel = vec2<f32>(p) + 0.5 + params.jitter;
    let ndc = pixel / vec2<f32>(params.size) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    return params.camera_position.xyz + (params.forward.xyz + params.right.xyz * ndc.x + params.up.xyz * ndc.y) * depth;
}

fn screen_position(m: mat4x4<f32>, p: vec3<f32>) -> vec2<f32> {
    let clip = m * vec4<f32>(p, 1.0);
    return (clip.xy / max(clip.w, 1.0e-4) * vec2<f32>(0.5, -0.5) + 0.5) * vec2<f32>(params.size);
}

// EnvBRDFApprox2 from the Integration Guide: how much a GGX surface reflects
// seen from this angle.
fn specular_albedo(f0: vec3<f32>, alpha: f32, n_dot_v: f32) -> vec3<f32> {
    let x = vec4<f32>(1.0, n_dot_v, n_dot_v * n_dot_v, n_dot_v * n_dot_v * n_dot_v);
    let y = vec4<f32>(1.0, alpha, alpha * alpha, alpha * alpha * alpha);
    // The guide's matrices are written by rows, WGSL's by columns.
    let m1 = transpose(mat2x2<f32>(0.99044, -1.28514, 1.29678, -0.755907));
    let m2 = transpose(mat3x3<f32>(1.0, 2.92338, 59.4188, 20.3225, -27.0302, 222.592, 121.563, 626.13, 316.627));
    let m3 = transpose(mat2x2<f32>(0.0365463, 3.32707, 9.0632, -9.04756));
    let m4 = transpose(mat3x3<f32>(1.0, 3.59685, -1.36772, 9.04401, -16.3174, 9.22949, 5.56589, 19.7886, -20.2123));
    var bias = dot(m1 * x.xy, y.xy) / dot(m2 * x.xyw, y.xyw);
    let scale = dot(m3 * x.xy, y.xy) / dot(m4 * x.xzw, y.xyw);
    bias *= clamp(f0.g * 50.0, 0.0, 1.0);
    return clamp(f0 * max(scale, 0.0) + max(bias, 0.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

@compute @workgroup_size(8, 8)
fn materials(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.size)) { return; }
    let pixel = vec2<i32>(id.xy);
    let index = index_of(pixel);
    let texel = gbuffer[index];
    let sum = accumulation[index];
    textureStore(color_out, pixel, vec4<f32>(min(sum.rgb / max(sum.a, 1.0), vec3<f32>(FAR)), 1.0));
    if (texel.object_id == 0u) {
        textureStore(diffuse_out, pixel, vec4<f32>(0.5, 0.5, 0.5, 1.0));
        textureStore(specular_out, pixel, vec4<f32>(0.0));
        textureStore(normal_out, pixel, vec4<f32>(0.0));
        return;
    }
    let packed = unpack4x8unorm(texel.albedo_roughness);
    let normal = octahedral_decode(texel.normal);
    let view = normalize(params.camera_position.xyz - world_position(pixel, texel.depth));
    let f0 = unpack4x8unorm(texel.specular_f0).rgb;
    textureStore(diffuse_out, pixel, vec4<f32>(packed.rgb * packed.rgb, 1.0));
    textureStore(specular_out, pixel,
        vec4<f32>(specular_albedo(f0 * f0, packed.a * packed.a, abs(dot(normal, view))), 1.0));
    textureStore(normal_out, pixel, vec4<f32>(normal, packed.a));
}

// How sharply the surface bends here, as one over its radius.
fn curvature(pixel: vec2<i32>, texel: GBuffer) -> f32 {
    let normal = octahedral_decode(texel.normal);
    let position = world_position(pixel, texel.depth);
    var result = 1.0e4;
    var found = false;
    for (var i = 0; i < 4; i++) {
        let q = pixel + vec2<i32>(select(-2, 2, (i & 1) != 0), 0) * i32(i < 2)
            + vec2<i32>(0, select(-2, 2, (i & 1) != 0)) * i32(i >= 2);
        if (!on_screen(q)) { continue; }
        let other = gbuffer[index_of(q)];
        if (other.object_id != texel.object_id) { continue; }
        let apart = length(world_position(q, other.depth) - position);
        result = min(result, length(octahedral_decode(other.normal) - normal) / max(apart, 1.0e-5));
        found = true;
    }
    return select(0.0, result, found);
}

// Motion of what a surface reflects: its own, plus how much further the image
// behind it shifts than the surface does when the camera moves.
fn reflection_motion(pixel: vec2<i32>, texel: GBuffer) -> vec2<f32> {
    let travelled = signals[index_of(pixel)].specular.w;
    let behind = travelled / (1.0 + 2.0 * travelled * curvature(pixel, texel));
    let surface = world_position(pixel, texel.depth);
    let image = surface + normalize(surface - params.camera_position.xyz) * behind;
    let shift = screen_position(params.previous_view_proj, image) - screen_position(params.view_proj, image);
    let own = screen_position(params.previous_view_proj, surface) - screen_position(params.view_proj, surface);
    return texel.motion + shift - own;
}

@compute @workgroup_size(8, 8)
fn geometry(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.size)) { return; }
    let pixel = vec2<i32>(id.xy);
    let texel = gbuffer[index_of(pixel)];
    var depth = FAR;
    var specular_motion = texel.motion;
    if (texel.object_id != 0u) {
        depth = texel.depth;
        // Only a sharp reflection has an image with a place of its own.
        if ((texel.object_id & ID_FLAGS) == 0u && unpack4x8unorm(texel.albedo_roughness).a < 0.3) {
            specular_motion = reflection_motion(pixel, texel);
        }
    }
    textureStore(depth_out, pixel, vec4<f32>(depth, 0.0, 0.0, 0.0));
    textureStore(motion_out, pixel, vec4<f32>(clamp(texel.motion, vec2<f32>(-FAR), vec2<f32>(FAR)), 0.0, 0.0));
    textureStore(specular_motion_out, pixel,
        vec4<f32>(clamp(specular_motion, vec2<f32>(-FAR), vec2<f32>(FAR)), 0.0, 0.0));
}
