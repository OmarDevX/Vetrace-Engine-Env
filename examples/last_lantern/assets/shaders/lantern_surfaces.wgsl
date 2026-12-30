// Procedural object materials for Last Lantern. Vetrace's uniform prefix.
struct SurfaceParams {
    params: array<vec4<f32>, 4>,
    color_a: vec4<f32>,
    color_b: vec4<f32>,
    time_health: vec4<f32>,
    light_direction_intensity: vec4<f32>,
    light_color_ambient: vec4<f32>,
    pbr_params: vec4<f32>,
    pbr_extra: vec4<f32>,
    light_counts: vec4<f32>,
    directional_lights: array<vec4<f32>, 4>,
    directional_colors: array<vec4<f32>, 4>,
    point_lights: array<vec4<f32>, 8>,
    point_colors_ranges: array<vec4<f32>, 8>,
};

struct FragmentInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

@group(0) @binding(0) var<uniform> cfg: SurfaceParams;

fn illumination(position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let key = cfg.light_direction_intensity;
    let diffuse = max(0.0, dot(normal, -normalize(key.xyz + vec3<f32>(0.0001))));
    var result = vec3<f32>(0.22 + 0.10 * max(normal.y, 0.0));
    result += cfg.light_color_ambient.rgb * diffuse * min(1.6, key.w) * 0.63;
    for (var i: u32 = 0u; i < min(u32(cfg.light_counts.y), 8u); i = i + 1u) {
        let source = cfg.point_lights[i];
        let radiance = cfg.point_colors_ranges[i];
        let delta = source.xyz - position;
        let distance_sq = max(0.12, dot(delta, delta));
        let facing = max(0.0, dot(normal, delta * inverseSqrt(distance_sq)));
        let falloff = 1.0 - smoothstep(max(0.1, radiance.w * 0.60), max(0.2, radiance.w), sqrt(distance_sq));
        result += radiance.rgb * facing * falloff * min(1.2, source.w * 0.20 / (0.65 + distance_sq));
    }
    return result;
}

@fragment
fn fs_main(input: FragmentInput) -> @location(0) vec4<f32> {
    let p = input.position;
    var n = normalize(input.normal);
    let mode = cfg.params[0].x;
    var pattern: f32;
    if (mode < 0.5) {
        // Quarter-sawn walnut: long irregular grain with fine dark pores.
        let across = p.x * 44.0 + 1.65 * sin(p.z * 1.7 + p.x * 1.25) + 0.36 * sin(p.z * 11.0 + p.x * 7.0);
        pattern = 0.20 + 0.59 * (0.5 + 0.5 * sin(across)) + 0.15 * sin(across * 2.37 + p.y * 4.0);
    } else if (mode < 1.5) {
        // Warm brushed bronze, with a shallow buffed streak near exposed edges.
        let brush = 0.5 + 0.5 * sin(p.y * 142.0 + p.x * 3.2 + p.z * 3.2);
        pattern = 0.28 + 0.24 * brush + 0.26 * max(n.y, 0.0);
    } else if (mode < 2.5) {
        // Cold ribbed metal, alternating-facing folds with small panel seams.
        let across = select(p.x, p.z, abs(n.x) > 0.5);
        let fold = across * 21.5;
        let rib = smoothstep(0.22, 0.78, 0.5 + 0.5 * sin(fold));
        let seam = smoothstep(0.86, 0.97, fract(across / 1.2));
        let tangent = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        n = normalize(n + tangent * cos(fold) * 0.23 * (1.0 - abs(n.y)));
        pattern = (0.24 + 0.65 * rib) * (1.0 - 0.32 * seam);
    } else {
        // Diffused signal glass. Steady at a glance, with a very small warm/cool shimmer.
        let glass = 0.5 + 0.5 * sin(p.y * 83.0 + (p.x + p.z) * 22.0);
        let drift = 1.0 + 0.035 * sin(cfg.time_health.x * 2.2 + p.x * 0.8);
        let emission = mix(cfg.color_b.rgb, cfg.color_a.rgb, 0.57 + 0.30 * glass);
        return vec4<f32>(screen_color(emission * drift * cfg.params[0].y), 1.0);
    }

    let base = mix(cfg.color_a.rgb, cfg.color_b.rgb, clamp(pattern, 0.0, 1.0));
    return vec4<f32>(screen_color(base * illumination(p, n)), 1.0);
}
