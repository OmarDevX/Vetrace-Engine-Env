// Surface buffer: redraws the visible opaque surfaces after the scene pass
// (depth test LessEqual against the scene depth, no depth writes) and stores
// what screen-space effects need to know about each pixel's material.
//
//   xy = world normal, octahedral-encoded in -1..1
//   z  = perceptual roughness (1 = fully matte, never reflects)
//   w  = metallic
//
// Pixels no opaque surface covers keep the clear value (0, 0, 1, 0): matte.

fn octahedral_encode(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / max(abs(n.x) + abs(n.y) + abs(n.z), 0.0001);
    if (n.z >= 0.0) {
        return p;
    }
    return (vec2<f32>(1.0) - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
}

fn surface_alpha_discard(input: FragmentInput, material_uv: vec2<f32>) -> bool {
    let base_tex = textureSample(base_color_texture, material_sampler, material_uv);
    let alpha = clamp(vetrace_custom.pbr_params.z * vetrace_custom.color_a.a * input.color.a * base_tex.a, 0.0, 1.0);
    let alpha_mode = vetrace_custom.pbr_extra.w;
    let alpha_cutoff = clamp(vetrace_custom.pbr_extra.z, 0.0, 1.0);
    return (alpha_mode > 0.5 && alpha_mode < 1.5 && alpha < alpha_cutoff) || alpha <= 0.001;
}

// Default (PBR) materials: the same roughness and metallic the lighting uses.
@fragment
fn fs_main(input: FragmentInput) -> @location(0) vec4<f32> {
    let material_uv = input.uv * max(vetrace_custom.params[0].xy, vec2<f32>(0.0001));
    if (surface_alpha_discard(input, material_uv)) {
        discard;
    }
    let mr_tex = textureSample(metallic_roughness_texture, material_sampler, material_uv);
    let roughness = clamp(vetrace_custom.pbr_params.x * mr_tex.g, 0.04, 1.0);
    let metallic = clamp(vetrace_custom.pbr_params.y * mr_tex.b, 0.0, 1.0);
    var n = normal_from_map(input);
    if (!input.front_facing) {
        n = -n;
    }
    return vec4<f32>(octahedral_encode(n), roughness, metallic);
}

// Custom-shader materials have no standard PBR inputs: they are recorded as
// matte, so they hide whatever was behind them without reflecting.
@fragment
fn fs_matte(input: FragmentInput) -> @location(0) vec4<f32> {
    var n = normalize(input.normal);
    if (!input.front_facing) {
        n = -n;
    }
    return vec4<f32>(octahedral_encode(n), 1.0, 0.0);
}
