// Writes the averaged path-traced image and its depth into the engine's scene
// targets, using the same display transform as the raster materials.

struct Resolve {
    size: vec2<u32>,
    tone_mapper: u32,
    exposure: f32,
    gamma: f32,
    _pad0: f32,
    _pad1: vec2<f32>,
};

@group(0) @binding(0) var<uniform> resolve: Resolve;
@group(0) @binding(1) var<storage, read> accumulation: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> scene_depth: array<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn aces_filmic(c: vec3<f32>) -> vec3<f32> {
    return clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn neutral_filmic(c: vec3<f32>) -> vec3<f32> {
    let x = max(c - 0.004, vec3<f32>(0.0));
    return clamp((x * (6.2 * x + 0.5)) / (x * (6.2 * x + 1.7) + 0.06), vec3<f32>(0.0), vec3<f32>(1.0));
}

struct Output {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> Output {
    let pixel = min(vec2<u32>(position.xy), resolve.size - 1u);
    let index = pixel.y * resolve.size.x + pixel.x;
    let value = accumulation[index];
    let exposed = value.rgb / max(value.a, 1.0) * max(resolve.exposure, 0.0001);
    var mapped = exposed;
    if (resolve.tone_mapper == 1u) {
        mapped = aces_filmic(exposed);
    } else if (resolve.tone_mapper == 2u) {
        mapped = neutral_filmic(exposed);
    } else if (resolve.tone_mapper == 3u) {
        mapped = exposed / (1.0 + exposed);
    }
    // The surface applies sRGB; gamma 2.2 therefore means "leave as is".
    let gamma = 2.2 / clamp(resolve.gamma, 1.0, 3.0);
    var output: Output;
    output.color = vec4<f32>(pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(gamma)), 1.0);
    output.depth = scene_depth[index];
    return output;
}
