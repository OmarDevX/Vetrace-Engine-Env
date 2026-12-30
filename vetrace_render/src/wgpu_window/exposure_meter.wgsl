// Measures how bright the scene is, before tone mapping. Each pixel drawn is the average
// brightness of one cell of it, as a base 2 logarithm, or `EMPTY`.

struct Meter {
    cells: vec4<f32>,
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
// Lamps and the sun could be any amount brighter than the rest.
const BRIGHT: vec3<f32> = vec3<f32>(8.0);

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) f32 {
    let size = vec2<f32>(textureDimensions(picture));
    var sum = 0.0;
    var count = 0.0;
    for (var i = 0u; i < 16u; i++) {
        let at = floor(position.xy) + (vec2<f32>(f32(i % 4u), f32(i / 4u)) + 0.5) / 4.0;
        let color = textureLoad(picture, vec2<i32>(mix(meter.area.xy, meter.area.zw, at / meter.cells.xy) * size), 0).rgb;
        let difference = abs(sqrt(color) - sqrt(max(meter.background.rgb, vec3<f32>(0.0))));
        if (meter.background.x >= 0.0 && max(difference.r, max(difference.g, difference.b)) < 0.004) { continue; }
        count += 1.0;
        sum += log2(max(dot(min(color, BRIGHT), vec3<f32>(0.2126, 0.7152, 0.0722)), DARK));
    }
    return select(EMPTY, sum / count, count > 0.0);
}
