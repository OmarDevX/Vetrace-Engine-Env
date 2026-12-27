// Shows what a Render Texture Camera films, like an old monitor.
struct Material {
    params: array<vec4<f32>, 4>,    // the size of the screen
    color_a: vec4<f32>,
    color_b: vec4<f32>,
    time_health: vec4<f32>,
};

struct FragmentInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@group(0) @binding(0) var<uniform> material: Material;
@group(0) @binding(2) var film_sampler: sampler;
@group(0) @binding(11) var film: texture_2d<f32>;

@fragment
fn fs_main(input: FragmentInput) -> @location(0) vec4<f32> {
    // Pictures repeat every meter on built-in shapes.
    let uv = input.uv / material.params[0].xy;
    let picture = textureSample(film, film_sampler, uv).rgb;
    let line = 0.93 + 0.07 * sin(uv.y * 500.0);
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    return vec4<f32>(picture * line * smoothstep(0.0, 0.03, edge), 1.0);
}
