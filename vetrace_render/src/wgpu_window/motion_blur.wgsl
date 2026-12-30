// What moves while the shutter is open leaves a streak. Everything moves with the camera;
// what also moves by itself was drawn into a picture of its own.
// p0: how long the shutter is open, near, far, time since the previous frame, or 0 to
// leave the picture as it is

// The longest streak to either side of a pixel, as a part of the picture's height.
const LONGEST: f32 = 0.025;
const SAMPLES: u32 = 14u;

fn load(source: texture_2d<f32>, at: vec2<i32>) -> vec4<f32> {
    return textureLoad(source, clamp(at, vec2<i32>(0), vec2<i32>(textureDimensions(source)) - 1), 0);
}

fn tile_width() -> i32 { return max(i32(ceil(LONGEST * post.screen_time.y)), 1); }

fn distance_at(at: vec2<i32>) -> f32 {
    let depth = textureLoad(scene_depth, clamp(at, vec2<i32>(0), vec2<i32>(post.screen_time.xy) - 1), 0);
    return post.p0.y * post.p0.z / max(post.p0.z - depth * (post.p0.z - post.p0.y), 0.0001);
}

// xy: half of the way that a pixel goes while the shutter is open, in pixels. z: how far
// away it is. `history_color` has the way of what moved by itself, from frame to frame.
@fragment
fn fs_motion(input: VsOut) -> @location(0) vec4<f32> {
    let at = vec2<i32>(input.position.xy);
    let depth = textureLoad(scene_depth, at, 0);
    let place = input.uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let world = post.inverse_view_proj * vec4<f32>(place, depth, 1.0);
    let before = post.previous_view_proj * vec4<f32>(world.xyz / world.w, 1.0);
    var way = select(vec2<f32>(0.0), place - before.xy / before.w, before.w > 0.0);
    let distance = distance_at(at);
    // What shows through holes in the object doesn't go with it. And ray tracing's edges are
    // not exactly where the same triangles have theirs.
    var beside = array<vec2<i32>, 5>(vec2<i32>(0), vec2<i32>(1, 0), vec2<i32>(-1, 0), vec2<i32>(0, 1), vec2<i32>(0, -1));
    for (var i = 0; i < 5; i++) {
        let own = load(history_color, at + beside[i]);
        if (own.a > 0.5 && abs(own.z - distance) < 0.05 * distance) { way = own.xy; break; }
    }
    if (post.p0.w <= 0.0) { return vec4<f32>(0.0, 0.0, distance, 0.0); }
    let half_way = way * vec2<f32>(0.5, -0.5) * post.screen_time.xy * 0.5 * post.p0.x / post.p0.w;
    let length = max(length(half_way), 0.0001);
    return vec4<f32>(half_way * min(1.0, LONGEST * post.screen_time.y / length), distance, 0.0);
}

fn longer(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> { return select(a, b, dot(b, b) > dot(a, a)); }

// The longest way in each tile, which is as wide as the longest streak.
@fragment
fn fs_tiles(input: VsOut) -> @location(0) vec4<f32> {
    let width = tile_width();
    let corner = vec2<i32>(input.position.xy) * width;
    var way = vec2<f32>(0.0);
    for (var y = 0; y < width; y++) {
        for (var x = 0; x < width; x++) { way = longer(way, load(scene_color, corner + vec2<i32>(x, y)).xy); }
    }
    return vec4<f32>(way, 0.0, 0.0);
}

// The same with the tiles around it, whose streaks may reach into this one.
@fragment
fn fs_spread(input: VsOut) -> @location(0) vec4<f32> {
    var way = vec2<f32>(0.0);
    for (var i = 0; i < 9; i++) { way = longer(way, load(scene_color, vec2<i32>(input.position.xy) + vec2<i32>(i % 3, i / 3) - 1).xy); }
    return vec4<f32>(way, 0.0, 0.0);
}

// How far along `way` a sample is, from -1 to 1. Neighbouring pixels take others.
fn step_along(i: u32, noise: f32) -> f32 { return (f32(i) + noise) / f32(SAMPLES) * 2.0 - 1.0; }

// `history_color` holds the motion, `surface_buffer` the longest one around.
@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let at = vec2<i32>(input.position.xy);
    let sharp = load(scene_color, at);
    let longest = load(surface_buffer, at / tile_width()).xy;
    if (dot(longest, longest) < 0.25) { return sharp; }
    let here = load(history_color, at);
    let noise = fract(52.9829189 * fract(dot(input.position.xy, vec2<f32>(0.06711056, 0.00583715))));

    // What this pixel shows as it moves itself. What is behind it stands in for what it hides.
    var own = sharp.rgb;
    if (dot(here.xy, here.xy) >= 0.25) {
        var sum = vec4<f32>(0.0);
        for (var i = 0u; i < SAMPLES; i++) {
            let place = at + vec2<i32>(round(here.xy * step_along(i, noise)));
            let nearer = in_front(load(history_color, place).z, here.z);
            sum += vec4<f32>(load(scene_color, place).rgb, 1.0) * (1.0 - nearer);
        }
        own = (sum.rgb + sharp.rgb * 0.01) / (sum.a + 0.01);
    }

    // What passes in front of it for a part of the time.
    var passing = vec4<f32>(0.0);
    for (var i = 0u; i < SAMPLES; i++) {
        let offset = longest * step_along(i, noise);
        let place = at + vec2<i32>(round(offset));
        let there = load(history_color, place);
        let reaches = clamp(length(there.xy) - length(offset) + 1.0, 0.0, 1.0) * step(0.25, dot(there.xy, there.xy));
        passing += vec4<f32>(load(scene_color, place).rgb, 1.0) * reaches * in_front(there.z, here.z);
    }
    passing /= f32(SAMPLES);
    return vec4<f32>(own * (1.0 - passing.a) + passing.rgb, sharp.a);
}

// Whether something at this distance is clearly in front of something at the other.
fn in_front(distance: f32, other: f32) -> f32 { return smoothstep(0.02, 0.08, (other - distance) / max(other, 0.001)); }
