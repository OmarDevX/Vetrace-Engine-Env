// The materials of the booth "Own shaders". What a shader returns is light that is tone
// mapped later; `screen_color` gives the light that shows as a color.
// This is the start of Vetrace's uniform.
struct Material {
    params: array<vec4<f32>, 4>,
    color_a: vec4<f32>,
    color_b: vec4<f32>,
    time_health: vec4<f32>,
    light_direction_intensity: vec4<f32>,
    light_color_ambient: vec4<f32>,
};

struct FragmentInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

@group(0) @binding(0) var<uniform> material: Material;

fn hash(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec3<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let x00 = mix(hash(cell), hash(cell + vec3<f32>(1.0, 0.0, 0.0)), s.x);
    let x10 = mix(hash(cell + vec3<f32>(0.0, 1.0, 0.0)), hash(cell + vec3<f32>(1.0, 1.0, 0.0)), s.x);
    let x01 = mix(hash(cell + vec3<f32>(0.0, 0.0, 1.0)), hash(cell + vec3<f32>(1.0, 0.0, 1.0)), s.x);
    let x11 = mix(hash(cell + vec3<f32>(0.0, 1.0, 1.0)), hash(cell + vec3<f32>(1.0, 1.0, 1.0)), s.x);
    return mix(mix(x00, x10, s.y), mix(x01, x11, s.y), s.z);
}

fn layers(p: vec3<f32>) -> f32 {
    return noise(p) * 0.55 + noise(p * 2.1) * 0.28 + noise(p * 4.3) * 0.17;
}

fn sunlight(normal: vec3<f32>) -> f32 {
    let light = material.light_direction_intensity;
    return 0.35 + max(dot(normal, -normalize(light.xyz + vec3<f32>(0.0001))), 0.0) * min(light.w * 0.25, 1.0);
}

@fragment
fn fs_main(input: FragmentInput) -> @location(0) vec4<f32> {
    let time = material.time_health.x;
    let p = input.position;
    let n = normalize(input.normal);
    let kind = u32(material.params[0].x + 0.5);
    if (kind == 0u) {
        // Lava: a dark crust with glowing cracks that creep.
        let warp = vec3<f32>(layers(p * 2.0 + time * 0.12), layers(p * 2.0 + 7.0), layers(p * 2.0 - time * 0.1));
        let crack = 1.0 - abs(layers(p * 2.6 + warp * 1.6) * 2.0 - 1.0);
        let heat = smoothstep(0.72, 0.98, crack);
        return vec4<f32>(screen_color(material.color_b.rgb * sunlight(n) + material.color_a.rgb * heat * 5.0), 1.0);
    }
    if (kind == 1u) {
        // A hologram: lines that rise, brighter towards the top and bottom.
        let line = 0.5 + 0.5 * sin(p.y * 70.0 - time * 5.0);
        let rim = 1.0 - abs(n.z);
        let flicker = 0.9 + 0.1 * sin(time * 23.0);
        return vec4<f32>(screen_color(mix(material.color_b.rgb, material.color_a.rgb, line) * (0.7 + 1.6 * rim) * flicker), 0.2 + 0.35 * line + 0.4 * rim);
    }
    if (kind == 2u) {
        // Polished marble.
        let vein = abs(sin(p.x * 3.0 + p.y * 2.0 + layers(p * 2.4) * 9.0));
        return vec4<f32>(mix(material.color_b.rgb, material.color_a.rgb, smoothstep(0.02, 0.35, vein)) * sunlight(n), 1.0);
    }
    // Water, seen from above.
    let wave = layers(vec3<f32>(p.x * 1.6 + time * 0.25, time * 0.35, p.z * 1.6 - time * 0.2));
    let shine = pow(1.0 - abs(wave * 2.0 - 1.0), 9.0);
    return vec4<f32>(screen_color(mix(material.color_b.rgb, material.color_a.rgb, wave * 0.55) + shine * 0.7), 1.0);
}
