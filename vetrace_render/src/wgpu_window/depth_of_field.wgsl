// What a lens does to things that are out of focus, on the finished light. At half the
// size of the picture, discs are gathered for what is behind the focus and for what is in
// front of it: the first stay behind sharp things, the others spread over them.
// p0: focus distance, blur as a part of the picture's height at 1 / distance, near, far

// The largest radius of a disc, as a part of the picture's height.
const LARGEST: f32 = 0.05;
// Each ring has 8 samples more than the one inside it.
const RINGS: u32 = 3u;

fn half_height() -> f32 { return max(floor(post.screen_time.y * 0.5), 1.0); }
fn largest_radius() -> f32 { return LARGEST * half_height(); }

fn load(source: texture_2d<f32>, at: vec2<i32>) -> vec4<f32> {
    return textureLoad(source, clamp(at, vec2<i32>(0), vec2<i32>(textureDimensions(source)) - 1), 0);
}

// The radius of the disc that a point becomes, in pixels of half the size. Negative in
// front of the focus. It is that of a lens, as in ray tracing's reference mode.
fn blur_radius(at: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(scene_depth));
    let depth = textureLoad(scene_depth, clamp(at, vec2<i32>(0), size - 1), 0);
    let near = post.p0.z;
    let far = post.p0.w;
    let distance = near * far / max(far - depth * (far - near), 0.0001);
    let radius = post.p0.y * (1.0 / post.p0.x - 1.0 / distance) * half_height();
    return clamp(radius, -largest_radius(), largest_radius());
}

fn spot(index: u32, ring: u32) -> vec2<f32> {
    let angle = 6.2831853 * (f32(index) + 0.5 * f32(ring & 1u)) / f32(8u * ring);
    return vec2<f32>(cos(angle), sin(angle)) * f32(ring) / (f32(RINGS) + 0.5);
}

// One pixel from four, each with its light and blur radius. What is sharp is left out, or
// it would shine into the blur around it. The radius is one of the side of the focus that
// is blurred most, and that of the brightest there: a small lamp keeps its own in front
// of a dark sky.
fn joined(four: array<vec4<f32>, 4>) -> vec4<f32> {
    var pixels = four;
    var nearest = 0.0;
    var farthest = 0.0;
    for (var i = 0; i < 4; i++) {
        nearest = min(nearest, pixels[i].a);
        farthest = max(farthest, pixels[i].a);
    }
    let side = select(1.0, -1.0, -nearest > farthest);
    var sum = vec4<f32>(0.0);
    var radius = vec2<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let light = pixels[i].rgb;
        sum += vec4<f32>(light, 1.0) * clamp(abs(pixels[i].a) * 2.0 - 1.0, 0.0001, 1.0);
        radius += vec2<f32>(pixels[i].a, 1.0) * clamp(pixels[i].a * side, 0.0, 1.0) * (0.0001 + light.r + light.g + light.b);
    }
    return vec4<f32>(sum.rgb / sum.a, radius.x / max(radius.y, 0.0000001));
}

// Light at half the size, and its blur radius.
@fragment
fn fs_setup(input: VsOut) -> @location(0) vec4<f32> {
    let corner = vec2<i32>(input.position.xy) * 2;
    var four: array<vec4<f32>, 4>;
    for (var i = 0; i < 4; i++) {
        let at = corner + vec2<i32>(i & 1, i >> 1u);
        four[i] = vec4<f32>(load(scene_color, at).rgb, blur_radius(at));
    }
    return joined(four);
}

// The same at half of that size, and so on. Wide discs are gathered from these, or small
// lamps would fall between the samples.
@fragment
fn fs_smaller(input: VsOut) -> @location(0) vec4<f32> {
    let corner = vec2<i32>(input.position.xy) * 2;
    var four: array<vec4<f32>, 4>;
    for (var i = 0; i < 4; i++) { four[i] = load(scene_color, corner + vec2<i32>(i & 1, i >> 1u)); }
    return joined(four);
}

// What is around `offset` from here, in the size whose pixels are as wide as the space
// between the samples of a disc.
fn gathered(here: vec2<i32>, offset: vec2<f32>, reach: f32) -> vec4<f32> {
    let spacing = reach / (f32(RINGS) + 0.5);
    let level = clamp(i32(round(log2(max(spacing, 1.0)))), 0, i32(textureNumLevels(scene_color)) - 1);
    let at = vec2<i32>(floor((vec2<f32>(here) + 0.5 + offset) / f32(1 << u32(level))));
    return textureLoad(scene_color, clamp(at, vec2<i32>(0), vec2<i32>(textureDimensions(scene_color, level)) - 1), level);
}

// The largest disc in front of the focus, for each tile as wide as the largest radius.
@fragment
fn fs_tiles(input: VsOut) -> @location(0) vec4<f32> {
    let width = i32(ceil(largest_radius()));
    let corner = vec2<i32>(input.position.xy) * width;
    var radius = 0.0;
    for (var y = 0; y < width; y++) {
        for (var x = 0; x < width; x++) { radius = max(radius, -load(scene_color, corner + vec2<i32>(x, y)).a); }
    }
    return vec4<f32>(radius);
}

// The same with the tiles around it, whose discs may reach into this one.
@fragment
fn fs_spread(input: VsOut) -> @location(0) vec4<f32> {
    var radius = 0.0;
    for (var i = 0; i < 9; i++) { radius = max(radius, load(scene_color, vec2<i32>(input.position.xy) + vec2<i32>(i % 3, i / 3) - 1).r); }
    return vec4<f32>(radius);
}

// Behind the focus: the light of the discs that reach this pixel. Not that of sharper
// things, which are in front. In front of the focus, what is probably hidden there: the
// average of what is around and further away.
@fragment
fn fs_far(input: VsOut) -> @location(0) vec4<f32> {
    let here = vec2<i32>(input.position.xy);
    let middle = load(scene_color, here);
    let reach = abs(middle.a);
    if (reach < 0.5) { return vec4<f32>(middle.rgb, 1.0); }
    let hidden = middle.a < 0.0;
    var sum = vec4<f32>(middle.rgb, 1.0) * select(1.0, 0.001, hidden);
    for (var ring = 1u; ring <= RINGS; ring++) {
        for (var i = 0u; i < 8u * ring; i++) {
            let offset = spot(i, ring) * reach;
            let found = gathered(here, offset, reach);
            let radius = min(found.a, reach);
            // A disc spreads its light over its area.
            let share = reach * reach / max(radius * radius, 1.0) * clamp(radius - length(offset) + 1.0, 0.0, 1.0);
            sum += vec4<f32>(found.rgb, 1.0) * select(share, clamp(found.a + 1.0, 0.0, 1.0), hidden);
        }
    }
    return sum / sum.a;
}

// In front of it: how much of this pixel the discs around cover, and their light.
@fragment
fn fs_near(input: VsOut) -> @location(0) vec4<f32> {
    let here = vec2<i32>(input.position.xy);
    let reach = load(history_color, here / i32(ceil(largest_radius()))).r;
    if (reach < 0.5) { return vec4<f32>(0.0); }
    var sum = vec4<f32>(0.0);
    for (var ring = 0u; ring <= RINGS; ring++) {
        for (var i = 0u; i < max(8u * ring, 1u); i++) {
            var offset = vec2<f32>(0.0);
            if (ring > 0u) { offset = spot(i, ring) * reach; }
            let found = gathered(here, offset, reach);
            let radius = max(-found.a, 0.0);
            let share = reach * reach / max(radius * radius, 1.0);
            sum += vec4<f32>(found.rgb, 1.0) * share * clamp(radius - length(offset) + 1.0, 0.0, 1.0) * step(0.25, radius);
        }
    }
    sum /= f32(1u + 4u * RINGS * (RINGS + 1u));
    // More than all of a pixel can't be covered.
    return sum / max(sum.a, 1.0);
}

// Fills what is left between the samples.
fn filled(here: vec2<i32>, spacing: f32) -> vec4<f32> {
    var sum = load(scene_color, here);
    for (var i = 0u; i < 8u; i++) {
        let angle = 0.7853982 * f32(i);
        sum += load(scene_color, here + vec2<i32>(round(vec2<f32>(cos(angle), sin(angle)) * spacing)));
    }
    return sum / 9.0;
}

@fragment
fn fs_fill_near(input: VsOut) -> @location(0) vec4<f32> {
    let here = vec2<i32>(input.position.xy);
    return filled(here, load(history_color, here / i32(ceil(largest_radius()))).r / (f32(RINGS) + 0.5) * 0.6);
}

@fragment
fn fs_fill_far(input: VsOut) -> @location(0) vec4<f32> {
    let here = vec2<i32>(input.position.xy);
    let reach = load(history_color, here).a;
    let light = load(scene_color, here);
    if (reach < 0.5) { return light; }
    var sum = light;
    for (var i = 0u; i < 8u; i++) {
        let angle = 0.7853982 * f32(i);
        let at = here + vec2<i32>(round(vec2<f32>(cos(angle), sin(angle)) * reach / (f32(RINGS) + 0.5) * 0.6));
        sum += load(scene_color, at) * clamp(load(history_color, at).a - reach * 0.5, 0.0, 1.0);
    }
    return sum / sum.a;
}

// Between the four pixels of the smaller picture around this place.
fn enlarged(source: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    let at = uv * vec2<f32>(textureDimensions(source)) - 0.5;
    let first = vec2<i32>(floor(at));
    let part = fract(at);
    return mix(
        mix(load(source, first), load(source, first + vec2<i32>(1, 0)), part.x),
        mix(load(source, first + vec2<i32>(0, 1)), load(source, first + vec2<i32>(1, 1)), part.x),
        part.y,
    );
}

// `history_color` holds what is behind the focus, `surface_buffer` what is in front.
@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let at = vec2<i32>(input.position.xy);
    let sharp = load(scene_color, at);
    let behind = enlarged(history_color, input.uv).rgb;
    let in_front = enlarged(surface_buffer, input.uv);
    let light = mix(sharp.rgb, behind, smoothstep(0.5, 1.5, abs(blur_radius(at))));
    return vec4<f32>(light * (1.0 - in_front.a) + in_front.rgb, sharp.a);
}
