// Fills the grid of `fog.wgsl`: first the light that falls on each cell, then what the
// camera sees of it.

@group(2) @binding(9) var fog_source: texture_3d<f32>;
@group(2) @binding(10) var fog_target: texture_storage_3d<rgba16float, write>;

// The place at `at` in the grid, with whole numbers at the corners of cells.
fn fog_position(at: vec3<f32>) -> vec3<f32> {
    let place = at / vec3<f32>(FOG_CELLS);
    let far = fog.inverse_view_proj * vec4<f32>(place.xy * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.5, 1.0);
    let way = far.xyz / far.w - fog.camera_position.xyz;
    return fog.camera_position.xyz + way * FOG_REACH * place.z * place.z / dot(way, fog.forward.xyz);
}

// Averages this frame's light in a cell with that of the frames before, which looked at
// other places in it.
fn keep_fog_light(cell: vec3<u32>, light: vec3<f32>) {
    let before = fog_place(fog_position(vec3<f32>(cell) + 0.5), fog.previous_view_proj, fog.previous_position.xyz, fog.previous_forward.xyz);
    let known = all(before >= vec3<f32>(0.0)) && all(before <= vec3<f32>(1.0));
    let kept = select(0.0, fog.previous_position.w, known);
    let average = mix(light, textureSampleLevel(fog_source, fog_sampler, before, 0.0).rgb, kept);
    textureStore(fog_target, cell, vec4<f32>(clamp(average, vec3<f32>(0.0), vec3<f32>(60000.0)), 1.0));
}

@compute @workgroup_size(8, 8, 1)
fn gather_fog(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= FOG_CELLS.xy)) { return; }
    var light = vec3<f32>(0.0);
    var shows = 1.0;
    var near = 0.0;
    for (var z = 0u; z < FOG_CELLS.z; z++) {
        let far = distance(fog_position(vec3<f32>(vec2<f32>(id.xy) + 0.5, f32(z + 1u))), fog.camera_position.xyz);
        let through = exp(-fog.color.w * (far - near));
        light += shows * (1.0 - through) * fog.color.rgb * textureLoad(fog_source, vec3<u32>(id.xy, z), 0).rgb;
        shows *= through;
        near = far;
        textureStore(fog_target, vec3<u32>(id.xy, z), vec4<f32>(light, shows));
    }
}
