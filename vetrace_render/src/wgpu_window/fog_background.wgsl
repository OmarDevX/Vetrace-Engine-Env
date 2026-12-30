// The fog in front of the sky, or of whatever color there is where nothing was drawn.

struct Camera {
    view_proj: mat4x4<f32>,
    camera_position: vec4<f32>,
    camera_forward: vec4<f32>,
    inverse_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) place: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    let place = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    return VsOut(vec4<f32>(place, 1.0, 1.0), place);
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let far = camera.inverse_view_proj * vec4<f32>(input.place, 0.5, 1.0);
    let way = far.xyz / far.w - camera.camera_position.xyz;
    let seen = fog_to(camera.camera_position.xyz, camera.camera_position.xyz + way * FOG_REACH / dot(way, camera.camera_forward.xyz));
    return vec4<f32>(clamp(seen.rgb * max(environment.post_process.x, 0.0001), vec3<f32>(0.0), vec3<f32>(60000.0)), seen.a);
}
