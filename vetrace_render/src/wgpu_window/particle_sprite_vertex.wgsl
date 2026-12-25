// Builds the quads of soft particle sprites, one per instance, on the GPU. The
// material block's spare `params` say how they are turned:
//   1.yzw  position of the camera they face
//   2      rotation of that camera, as a quaternion
//   3      columns and rows of pictures, and how far to stay off their edges

struct Particle {
    @location(0) center_size: vec4<f32>,
    @location(1) stretch_rotation: vec4<f32>,
    @location(2) color: vec4<f32>,
    // How much of its life is over, and a random number.
    @location(3) life: vec2<f32>,
    @location(4) picture: u32,
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) tangent: vec4<f32>,
    @location(5) lightmap_uv: vec2<f32>,
};

fn rotated(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

@vertex
fn vs_main(@builtin(vertex_index) corner: u32, particle: Particle) -> VsOut {
    let center = particle.center_size.xyz;
    let half_size = particle.center_size.w * 0.5;
    let right = rotated(object.params[2], vec3<f32>(1.0, 0.0, 0.0));
    let up = rotated(object.params[2], vec3<f32>(0.0, 1.0, 0.0));
    let spin = vec2<f32>(cos(particle.stretch_rotation.w), sin(particle.stretch_rotation.w));
    var x = (right * spin.x + up * spin.y) * half_size;
    var y = (up * spin.x - right * spin.y) * half_size;

    // A streak lies along its stretch, and turns its width to the camera.
    let stretch = particle.stretch_rotation.xyz;
    let stretch_length = length(stretch);
    let side = cross(stretch, object.params[1].yzw - center);
    let side_length = length(side);
    if (stretch_length > 1.0e-4 && side_length > 1.0e-12) {
        x = side / side_length * half_size;
        y = stretch / stretch_length * (half_size + stretch_length * 0.5);
    }

    // Top left, bottom left, top right, bottom right.
    let from_left = f32(corner >> 1u);
    let from_top = f32(corner & 1u);
    let place = center + x * (from_left * 2.0 - 1.0) + y * (1.0 - from_top * 2.0);

    let sheet = object.params[3].xy;
    let picture = particle.picture % u32(sheet.x * sheet.y);
    let cell = vec2<f32>(f32(picture % u32(sheet.x)), f32(picture / u32(sheet.x)));
    let inset = object.params[3].zw * sheet;
    let within = mix(inset, vec2<f32>(1.0) - inset, vec2<f32>(from_left, from_top));

    var out: VsOut;
    out.world_position = place;
    out.normal = normalize(cross(x, y));
    out.uv = (cell + within) / sheet;
    out.color = particle.color;
    out.tangent = vec4<f32>(normalize(x), 1.0);
    out.lightmap_uv = particle.life;
    out.position = camera.view_proj * vec4<f32>(place, 1.0);
    return out;
}
