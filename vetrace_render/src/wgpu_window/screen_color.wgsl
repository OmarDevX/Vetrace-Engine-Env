
// Added to every custom object shader, with `tone_mapping.wgsl` before it. What such a
// shader returns is light, which is tone mapped with the rest of the picture. This gives
// the light that shows on screen as a color, whatever the exposure is.
struct VetraceEnvironmentStart {
    counts: vec4<u32>,
    params0: vec4<f32>,
    params1: vec4<f32>,
    post_process: vec4<f32>,
};
@group(2) @binding(3) var<uniform> vetrace_environment_start: VetraceEnvironmentStart;

fn screen_color(color: vec3<f32>) -> vec3<f32> {
    // Reflection probes keep light as it is.
    if (vetrace_environment_start.params1.w >= 0.5) { return color; }
    let post = vetrace_environment_start.post_process;
    return undo_tone_mapping(color, i32(post.z), post.y);
}
