// How light becomes colours that a screen can show, and back. `PostProcessing::shown` and
// `PostProcessing::light_for` do the same.

fn rational(x: vec3<f32>, a: f32, b: f32, c: f32, d: f32, e: f32) -> vec3<f32> {
    return (x * (a * x + b)) / (x * (c * x + d) + e);
}

// `light` has the exposure in it already.
fn tone_map(light: vec3<f32>, mapper: i32, gamma: f32) -> vec3<f32> {
    let x = clamp(light, vec3<f32>(0.0), vec3<f32>(65000.0));
    var color = x;
    if (mapper == 1) {
        color = rational(x, 2.51, 0.03, 2.43, 0.59, 0.14);
    } else if (mapper == 2) {
        color = rational(max(x - 0.004, vec3<f32>(0.0)), 6.2, 0.5, 6.2, 1.7, 0.06);
    } else if (mapper == 3) {
        color = x / (1.0 + x);
    }
    // The surface applies sRGB, so a gamma of 2.2 leaves the picture as it is.
    return pow(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2 / clamp(gamma, 1.0, 3.0)));
}

// The x for which `rational` is y.
fn undo_rational(y: vec3<f32>, a: f32, b: f32, c: f32, d: f32, e: f32) -> vec3<f32> {
    let p = a - c * y;
    let q = b - d * y;
    return (sqrt(q * q + 4.0 * p * e * y) - q) / (2.0 * p);
}

// The light that `tone_map` shows as this colour. White could be anything, so it stops
// just short of it.
fn undo_tone_mapping(color: vec3<f32>, mapper: i32, gamma: f32) -> vec3<f32> {
    let y = min(pow(max(color, vec3<f32>(0.0)), vec3<f32>(clamp(gamma, 1.0, 3.0) / 2.2)), vec3<f32>(0.99));
    if (mapper == 1) { return undo_rational(y, 2.51, 0.03, 2.43, 0.59, 0.14); }
    if (mapper == 2) { return undo_rational(y, 6.2, 0.5, 6.2, 1.7, 0.06) + 0.004; }
    if (mapper == 3) { return y / (1.0 - y); }
    return y;
}
