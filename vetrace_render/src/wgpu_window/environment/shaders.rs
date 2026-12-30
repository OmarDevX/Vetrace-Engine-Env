use super::*;

pub(super) const SKY_WGSL: &str = r#"
struct Camera {
    view_proj: mat4x4<f32>,
    camera_position: vec4<f32>,
    camera_forward: vec4<f32>,
    inverse_view_proj: mat4x4<f32>,
};

struct EnvironmentUniform {
    slots_counts: vec4<u32>,
    params0: vec4<f32>,
    params1: vec4<f32>,
    post_process: vec4<f32>,
    sun_direction: vec4<f32>, // w = radius in radians
    sun_radiance: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

@group(1) @binding(0)
var environment_cubemaps: texture_cube_array<f32>;

@group(1) @binding(1)
var environment_sampler: sampler;

@group(1) @binding(3)
var<uniform> environment: EnvironmentUniform;

struct SkyVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) clip_xy: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> SkyVertexOutput {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var output: SkyVertexOutput;
    output.clip_xy = positions[vertex_index];
    output.position = vec4<f32>(output.clip_xy, 1.0, 1.0);
    return output;
}

fn rotate_direction(direction: vec3<f32>, radians: f32) -> vec3<f32> {
    let sine = sin(radians);
    let cosine = cos(radians);
    return vec3<f32>(
        direction.x * cosine - direction.z * sine,
        direction.y,
        direction.x * sine + direction.z * cosine,
    );
}

fn smooth_transition(value: f32) -> f32 {
    let t = clamp(value, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn sample_slot(slot: u32, direction: vec3<f32>) -> vec3<f32> {
    if (slot == 0u) {
        return vec3<f32>(0.0);
    }
    return textureSampleLevel(environment_cubemaps, environment_sampler, direction, i32(slot), 0.0).rgb;
}

// The sun, cut off where it has set.
fn sun_disc(direction: vec3<f32>) -> vec3<f32> {
    let radius = environment.sun_direction.w;
    let angle = 2.0 * asin(min(0.5 * length(direction - environment.sun_direction.xyz), 1.0));
    let pixel = max(length(vec2<f32>(dpdx(direction.y), dpdy(direction.y))), 0.00001);
    let inside = 1.0 - smoothstep(radius - pixel, radius + pixel, angle);
    let risen = smoothstep(-pixel, pixel, direction.y + 0.008);
    return environment.sun_radiance.rgb * select(0.0, inside * risen, radius > 0.0);
}

@fragment
fn fs_main(input: SkyVertexOutput) -> @location(0) vec4<f32> {
    let far_world = camera.inverse_view_proj * vec4<f32>(input.clip_xy, 1.0, 1.0);
    let safe_w = select(0.00001, far_world.w, abs(far_world.w) > 0.00001);
    let world_position = far_world.xyz / safe_w;
    let view = normalize(world_position - camera.camera_position.xyz);
    let direction = rotate_direction(view, environment.params0.z);
    let primary = sample_slot(environment.slots_counts.x, direction);
    let secondary = sample_slot(environment.slots_counts.y, direction);
    let radiance = mix(primary, secondary, smooth_transition(environment.params0.x)) * max(environment.params0.y, 0.0);
    // Reflection probes keep light as it is.
    let exposure = select(max(environment.post_process.x, 0.0001), 1.0, environment.params1.w >= 0.5);
    return vec4<f32>(clamp((radiance + sun_disc(view)) * exposure, vec3<f32>(0.0), vec3<f32>(60000.0)), 1.0);
}
"#;

pub(super) const REFLECTION_PREFILTER_WGSL: &str = include_str!("../environment_prefilter.wgsl");
