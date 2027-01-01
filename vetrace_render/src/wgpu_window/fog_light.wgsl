// Fills the grid of `fog.wgsl`: first the light that falls on each cell, then what the
// camera sees of it.

// w: how many looks for light a cell's light is from.
@group(2) @binding(9) var fog_source: texture_3d<f32>;
@group(2) @binding(10) var fog_target: texture_storage_3d<rgba16float, write>;
// Light without sharp shadows, of which a look only finds some by chance. w: how many slices
// away the camera sees a wall there.
@group(2) @binding(11) var fog_soft_source: texture_3d<f32>;
@group(2) @binding(12) var fog_soft_target: texture_storage_3d<rgba16float, write>;

// The place at `at` in the grid, with whole numbers at the corners of cells.
fn fog_position(at: vec3<f32>) -> vec3<f32> {
    let place = at / vec3<f32>(FOG_CELLS);
    let far = fog.inverse_view_proj * vec4<f32>(place.xy * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.5, 1.0);
    let way = far.xyz / far.w - fog.camera_position.xyz;
    return fog.camera_position.xyz + way * FOG_REACH * place.z * place.z / dot(way, fog.forward.xyz);
}

// A wall that is further away than any cell.
const FOG_NO_WALL: f32 = 1000.0;
// How many slices behind a wall have the light in front of it.
const FOG_BEHIND_WALLS: f32 = 2.0;

// Whether a cell in the given slice is cut by a wall that the camera sees `wall` slices
// away, or right behind it. It then only looks for light in front of the wall, because light
// from the other side would shine through.
fn fog_at_wall(slice: f32, wall: f32) -> bool { return slice + 1.0 > wall && slice < wall + FOG_BEHIND_WALLS; }

// Where in a cell to look for light, for `place` from 0 to 1.
fn fog_look(cell: vec3<u32>, place: vec3<f32>, wall: f32) -> vec3<f32> {
    let slice = f32(cell.z);
    var at = slice + place.z;
    if (fog_at_wall(slice, wall)) { at = mix(min(slice, floor(wall)), wall, place.z); }
    return fog_position(vec3<f32>(vec2<f32>(cell.xy) + place.xy, at));
}

struct FogPast {
    light: vec3<f32>,
    soft: vec3<f32>,
    // None for a cell that has just come into view.
    looks: f32,
};

// The light in a cell in the frames before, which looked at other places in it.
fn fog_past(cell: vec3<u32>, wall: f32) -> FogPast {
    let place = fog_place(fog_position(vec3<f32>(cell) + 0.5), fog.previous_view_proj, fog.previous_position.xyz, fog.previous_forward.xyz);
    if (fog.previous_position.w <= 0.0 || any(place < vec3<f32>(0.0)) || any(place > vec3<f32>(1.0))) { return FogPast(); }
    let light = textureSampleLevel(fog_source, fog_sampler, place, 0.0);
    let soft = textureSampleLevel(fog_soft_source, fog_sampler, place, 0.0);
    // Light from the other side of a wall that wasn't in the way, or no longer is.
    let slice = f32(cell.z);
    let past_slice = place.z * f32(FOG_CELLS.z) - 0.5;
    if (fog_at_wall(slice, wall) != fog_at_wall(past_slice, soft.a) && abs((wall - slice) - (soft.a - past_slice)) > 1.0) { return FogPast(); }
    return FogPast(light.rgb, soft.rgb, light.a);
}

// Its average with that of this frame's looks. All looks count the same at first, so that
// a chance find does not stay for long. Without any looks, a cell's light stays as it is.
fn fog_average(past: FogPast, before: vec3<f32>, now: vec3<f32>, looks: f32) -> vec3<f32> {
    let kept = select(min(past.looks / (past.looks + looks), fog.previous_position.w), 1.0, looks <= 0.0);
    return clamp(mix(now, before, kept), vec3<f32>(0.0), vec3<f32>(60000.0));
}

fn keep_fog_light(cell: vec3<u32>, past: FogPast, light: vec3<f32>, looks: f32) {
    textureStore(fog_target, cell, vec4<f32>(fog_average(past, past.light, light, looks), min(past.looks + looks, 100.0)));
}

fn keep_soft_fog_light(cell: vec3<u32>, past: FogPast, soft: vec3<f32>, looks: f32, wall: f32) {
    textureStore(fog_soft_target, cell, vec4<f32>(fog_average(past, past.soft, soft, looks), wall));
}

// How many looks make a cell's light good enough.
const FOG_ENOUGH_LOOKS: f32 = 16.0;

// Neighbours share their soft light, so that what one of them found by chance is no spot.
// They reach further while they have not looked often enough. Sharp shadows stay sharp.
// Pictures that are averaged, without anything kept, lose their noise by that.
fn fog_light_in(cell: vec3<u32>) -> vec3<f32> {
    let light = textureLoad(fog_source, cell, 0);
    if (textureDimensions(fog_soft_source).x == 1u) { return light.rgb; }
    if (fog.previous_position.w <= 0.0) { return light.rgb + textureLoad(fog_soft_source, cell, 0).rgb; }
    let reach = 1.0 + clamp(1.0 - light.a / FOG_ENOUGH_LOOKS, 0.0, 1.0);
    var soft = vec4<f32>(0.0);
    for (var i = 0; i < 9; i++) {
        let beside = vec2<f32>(f32(i % 3), f32(i / 3)) - 1.0;
        let place = (vec3<f32>(cell) + 0.5 + vec3<f32>(beside * reach, 0.0)) / vec3<f32>(FOG_CELLS);
        soft += vec4<f32>(textureSampleLevel(fog_soft_source, fog_sampler, place, 0.0).rgb, 1.0) * (2.0 - abs(beside.x)) * (2.0 - abs(beside.y));
    }
    return light.rgb + soft.rgb / soft.a;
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
        light += shows * (1.0 - through) * fog.color.rgb * fog_light_in(vec3<u32>(id.xy, z));
        shows *= through;
        near = far;
        textureStore(fog_target, vec3<u32>(id.xy, z), vec4<f32>(light, shows));
    }
}
