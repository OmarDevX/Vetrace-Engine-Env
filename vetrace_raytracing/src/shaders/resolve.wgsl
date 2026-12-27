// Writes the averaged path-traced image and its depth into the engine's scene
// targets, using the same display transform as the raster materials.

struct Resolve {
    size: vec2<u32>,
    tone_mapper: u32,
    exposure: f32,
    gamma: f32,
    // Used by `fs_texture`: what the texture holds, and the size of the traced
    // image, which `scene_depth` has.
    view: u32,
    render_size: vec2<u32>,
    // The image's first pixel in the target.
    origin: vec2<u32>,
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

// The display transform of the raster materials.
fn display(radiance: vec3<f32>) -> vec3<f32> {
    let exposed = radiance * max(resolve.exposure, 0.0001);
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
    return pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(gamma));
}

struct Output {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> Output {
    let pixel = min(vec2<u32>(position.xy) - resolve.origin, resolve.size - 1u);
    let index = pixel.y * resolve.size.x + pixel.x;
    let value = accumulation[index];
    var output: Output;
    output.color = vec4<f32>(display(value.rgb / max(value.a, 1.0)), 1.0);
    output.depth = scene_depth[index];
    return output;
}

@group(0) @binding(3) var source: texture_2d<f32>;

// `view`: see `DlssView`.
const SHOW_COLOUR: u32 = 0u;
const SHOW_ALBEDO: u32 = 1u;
const SHOW_NORMALS: u32 = 2u;
const SHOW_ROUGHNESS: u32 = 3u;
const SHOW_DEPTH: u32 = 4u;
const SHOW_MOTION: u32 = 5u;
const SHOW_ONE: u32 = 6u;

fn traced_depth(p: vec2<i32>) -> f32 {
    let q = vec2<u32>(clamp(p, vec2<i32>(0), vec2<i32>(resolve.render_size) - 1));
    return scene_depth[q.y * resolve.render_size.x + q.x];
}

// The smaller of the steps to either side: the one that stays on the surface.
fn slope(before: f32, here: f32, after: f32) -> f32 {
    let back = here - before;
    let forward = after - here;
    return select(back, forward, abs(forward) < abs(back));
}

// The traced depth between pixel centres, for what is rasterized on top at the
// output resolution. Device depth is linear across a flat surface on screen, so
// following its slope is exact there; repeating the nearest pixel's instead
// lets lines show through surfaces seen at a grazing angle.
fn upscaled_depth(uv: vec2<f32>) -> f32 {
    let at = uv * vec2<f32>(resolve.render_size) - 0.5;
    let p = vec2<i32>(floor(at + 0.5));
    let offset = at - vec2<f32>(p);
    let here = traced_depth(p);
    let x = slope(traced_depth(p - vec2<i32>(1, 0)), here, traced_depth(p + vec2<i32>(1, 0)));
    let y = slope(traced_depth(p - vec2<i32>(0, 1)), here, traced_depth(p + vec2<i32>(0, 1)));
    return clamp(here + x * offset.x + y * offset.y, 0.0, 1.0);
}

// Draws a texture over the whole area, which may be larger than it and than the
// traced image.
@fragment
fn fs_texture(@builtin(position) position: vec4<f32>) -> Output {
    let uv = (position.xy - vec2<f32>(resolve.origin)) / vec2<f32>(resolve.size);
    let texel = min(vec2<u32>(uv * vec2<f32>(textureDimensions(source))), textureDimensions(source) - 1u);
    let value = textureLoad(source, texel, 0);
    var color = value.rgb;
    if (resolve.view == SHOW_COLOUR) {
        color = display(value.rgb);
    } else if (resolve.view == SHOW_NORMALS) {
        color = value.rgb * 0.5 + 0.5;
    } else if (resolve.view == SHOW_ROUGHNESS) {
        color = vec3<f32>(value.a);
    } else if (resolve.view == SHOW_DEPTH) {
        color = vec3<f32>(value.r / (value.r + 8.0));
    } else if (resolve.view == SHOW_MOTION) {
        // Grey is still; a tenth of the range is one pixel.
        color = vec3<f32>(0.5 + value.rg * 0.1, 0.5);
    } else if (resolve.view == SHOW_ONE) {
        color = vec3<f32>(value.r);
    }
    var output: Output;
    output.color = vec4<f32>(color, 1.0);
    output.depth = upscaled_depth(uv);
    return output;
}
