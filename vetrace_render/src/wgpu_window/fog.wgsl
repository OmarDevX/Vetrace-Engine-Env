// Fog that light falls into. A grid of cells in front of the camera knows how much light
// the fog between it and the camera sends there, and how much of what is behind still shows.
// Other cameras, and what is beyond the grid, get fog in which the sun shines everywhere.

const FOG_CELLS: vec3<u32> = vec3<u32>(160u, 90u, 64u);
// How far the grid goes. Its cells are thinner near the camera.
const FOG_REACH: f32 = 100.0;

struct Fog {
    view_proj: mat4x4<f32>,
    inverse_view_proj: mat4x4<f32>,
    previous_view_proj: mat4x4<f32>,
    camera_position: vec4<f32>,
    forward: vec4<f32>,
    // w: how much of a cell's light comes from the frames before.
    previous_position: vec4<f32>,
    previous_forward: vec4<f32>,
    // w: density.
    color: vec4<f32>,
    // w: how much more light goes on straight than back, from -1 to 1.
    to_sun: vec4<f32>,
    // w: a glow that needs no light.
    sun: vec4<f32>,
    // Where in the cells this frame looks for light.
    jitter: vec4<f32>,
};

@group(2) @binding(6) var<uniform> fog: Fog;
@group(2) @binding(7) var fog_volume: texture_3d<f32>;
@group(2) @binding(8) var fog_sampler: sampler;

// How much of the light that falls on fog it turns to the side, for white fog that hides
// everything behind it.
const FOG_BRIGHTNESS: f32 = 0.18;

// The part of light from direction `l` that fog sends to who looks in the direction `v`.
fn fog_turns(v: vec3<f32>, l: vec3<f32>) -> f32 {
    let g = clamp(fog.to_sun.w, -0.95, 0.95);
    let phase = (1.0 - g * g) / pow(max(1.0 + g * g - 2.0 * g * dot(v, l), 0.0001), 1.5);
    return clamp(phase, 0.25, 3.0) * FOG_BRIGHTNESS;
}

// Where a point is in a grid that is seen from `camera`, from 0 to 1 inside of it.
fn fog_place(position: vec3<f32>, view_proj: mat4x4<f32>, camera: vec3<f32>, forward: vec3<f32>) -> vec3<f32> {
    let clip = view_proj * vec4<f32>(position, 1.0);
    let depth = max(dot(position - camera, forward), 0.0);
    return vec3<f32>(clip.xy / max(clip.w, 0.0001) * vec2<f32>(0.5, -0.5) + 0.5, sqrt(depth / FOG_REACH));
}

// The light that fog between `camera` and `position` sends to it, and how much of what is
// there still shows.
fn fog_to(camera: vec3<f32>, position: vec3<f32>) -> vec4<f32> {
    if (fog.color.w <= 0.0) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }
    let way = position - camera;
    let distance = length(way);
    let sunny = fog.color.rgb * (fog.sun.w + fog.sun.rgb * fog_turns(way / max(distance, 0.0001), fog.to_sun.xyz));
    var near = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var beyond = distance;
    if (textureDimensions(fog_volume).x > 1u && all(camera == fog.camera_position.xyz)) {
        let place = fog_place(position, fog.view_proj, camera, fog.forward.xyz);
        // Each cell has what is in front of its far end.
        near = textureSampleLevel(fog_volume, fog_sampler, vec3<f32>(place.xy, min(place.z, 1.0) - 0.5 / f32(FOG_CELLS.z)), 0.0);
        beyond = distance * max(1.0 - 1.0 / max(place.z * place.z, 0.0001), 0.0);
    }
    let shows = exp(-fog.color.w * beyond);
    return vec4<f32>(near.rgb + near.a * (1.0 - shows) * sunny, near.a * shows);
}
