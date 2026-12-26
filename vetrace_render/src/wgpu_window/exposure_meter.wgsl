// Measures how bright the scene is behind the finished picture. Each pixel drawn is
// the average brightness of one cell of it, as a base 2 logarithm, or `EMPTY`.

struct Meter {
    cells: vec2<f32>,
    tone_mapper: u32,
    gamma: f32,
    // Exposure doesn't change this colour, so it says nothing. Negative for none.
    background: vec4<f32>,
    // Edges of what to measure, as parts of the picture.
    area: vec4<f32>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<uniform> meter: Meter;

const EMPTY: f32 = 1000.0;
// Black may be anything from this down. Counting it as nothing at all would blow out
// what is lit next to it.
const DARK: f32 = 0.0078125;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

// The x for which (a x² + b x) / (c x² + d x + e) is y.
fn solve(y: vec3<f32>, a: f32, b: f32, c: f32, d: f32, e: f32) -> vec3<f32> {
    let p = a - c * y;
    let q = b - d * y;
    return (sqrt(q * q + 4.0 * p * e * y) - q) / (2.0 * p);
}

// Undoes the display transform of the materials. White could have been anything.
fn exposed_radiance(color: vec3<f32>) -> vec3<f32> {
    let mapped = min(pow(color, vec3<f32>(clamp(meter.gamma, 1.0, 3.0) / 2.2)), vec3<f32>(0.99));
    var exposed = mapped;
    if (meter.tone_mapper == 1u) {
        exposed = solve(mapped, 2.51, 0.03, 2.43, 0.59, 0.14);
    } else if (meter.tone_mapper == 2u) {
        exposed = solve(mapped, 6.2, 0.5, 6.2, 1.7, 0.06) + 0.004;
    } else if (meter.tone_mapper == 3u) {
        exposed = mapped / (1.0 - mapped);
    }
    return min(exposed, vec3<f32>(8.0));
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) f32 {
    let size = vec2<f32>(textureDimensions(picture));
    var sum = 0.0;
    var count = 0.0;
    for (var i = 0u; i < 16u; i++) {
        let at = floor(position.xy) + (vec2<f32>(f32(i % 4u), f32(i / 4u)) + 0.5) / 4.0;
        let color = textureLoad(picture, vec2<i32>(mix(meter.area.xy, meter.area.zw, at / meter.cells) * size), 0).rgb;
        let difference = abs(sqrt(color) - sqrt(max(meter.background.rgb, vec3<f32>(0.0))));
        if (meter.background.x >= 0.0 && max(difference.r, max(difference.g, difference.b)) < 0.004) { continue; }
        count += 1.0;
        sum += log2(max(dot(exposed_radiance(color), vec3<f32>(0.2126, 0.7152, 0.0722)), DARK));
    }
    return select(EMPTY, sum / count, count > 0.0);
}
