// Spatiotemporal variance-guided filtering (Schied et al. 2017) of the split
// signals, with a short second history that pulls the long one along when the
// lighting changes (as in ReLAX), and temporal anti-aliasing at the end.

struct Params {
    view_proj: mat4x4<f32>,
    previous_view_proj: mat4x4<f32>,
    size: vec2<u32>,
    history_valid: u32,
    camera_moved: u32,
    camera_position: vec4<f32>,
    // A point at view depth z behind normalized device coordinates (x, y) is
    // camera + z * (forward + x * right + y * up).
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    jitter: vec2<f32>,
    // Lights or emitters changed, which can move shadows anywhere, and by how
    // much of their total, from 0 to 1.
    lights_changed: u32,
    light_change: f32,
    fog: vec4<f32>,
    fog_sun_direction: vec4<f32>,
    fog_sun_color: vec4<f32>,
};

struct GBuffer {
    normal: u32,
    depth: f32,
    albedo_roughness: u32,
    object_id: u32,
    motion: vec2<f32>,
    previous_depth: f32,
    _pad: u32,
};

struct Signals {
    diffuse: vec4<f32>,
    specular: vec4<f32>,
    emission: vec4<f32>,
};

// Colours are half floats. `a` holds the history length in frames.
struct History {
    diffuse: vec2<u32>,
    specular: vec2<u32>,
    diffuse_fast: vec2<u32>,
    specular_fast: vec2<u32>,
    moments: vec4<f32>,     // luminance and its square: diffuse xy, specular zw
    normal: u32,
    depth: f32,
    object_id: u32,
    _pad: u32,
};

// `a` holds the variance of the luminance.
struct Filtered {
    diffuse: vec2<u32>,
    specular: vec2<u32>,
};

struct Iteration {
    step: u32,
    feedback: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> gbuffer: array<GBuffer>;
@group(0) @binding(2) var<storage, read> signals: array<Signals>;
@group(0) @binding(3) var<storage, read> history_before: array<History>;
@group(0) @binding(4) var<storage, read_write> history: array<History>;
@group(0) @binding(5) var<storage, read> filter_in: array<Filtered>;
@group(0) @binding(6) var<storage, read_write> filter_out: array<Filtered>;
@group(0) @binding(7) var<storage, read> image_before: array<vec2<u32>>;
@group(0) @binding(8) var<storage, read_write> image: array<vec2<u32>>;
@group(0) @binding(9) var<storage, read_write> output: array<vec4<f32>>;
@group(0) @binding(10) var<uniform> iteration: Iteration;
// One value per block of `BLOCK` pixels square: how much of the history a
// sudden change has made worthless, and how much of it moving things reach.
@group(0) @binding(11) var<storage, read_write> changes: array<vec2<f32>>;

// Bits of the G-buffer's object ID, as the path tracer writes them.
const ID_GLASS: u32 = 0x80000000u;
const ID_THROUGH: u32 = 0x40000000u;
const ID_FLAGS: u32 = 0xc0000000u;

const BLOCK: u32 = 8u;
const SKIP_HISTORY: f32 = 24.0;

// Frames of history where nothing changes, and where something moving casts
// light or shadow.
const MAX_HISTORY: f32 = 96.0;
const CHANGING_HISTORY: f32 = 8.0;
// Frames of history for reflections and glass while something moves, since
// what they show does not move with their surface.
const SHARP_HISTORY: f32 = 5.0;
// The same where the reflection or what is seen through can be followed.
const FOLLOWED_HISTORY: f32 = 12.0;
const FAST_HISTORY: f32 = 3.0;
// Times its brightest neighbour that a reflection sample may reach.
const SPARKLE_BOUND: f32 = 2.0;

fn luminance(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }

fn pack4(v: vec4<f32>) -> vec2<u32> {
    let c = clamp(v, vec4<f32>(-65000.0), vec4<f32>(65000.0));
    return vec2<u32>(pack2x16float(c.xy), pack2x16float(c.zw));
}

fn unpack4(v: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(v.x), unpack2x16float(v.y));
}

fn octahedral_decode(packed: u32) -> vec3<f32> {
    let e = unpack2x16snorm(packed);
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

fn index_of(p: vec2<i32>) -> u32 { return u32(p.y) * params.size.x + u32(p.x); }

fn on_screen(p: vec2<i32>) -> bool {
    return all(p >= vec2<i32>(0)) && all(p < vec2<i32>(params.size));
}

// Direction from the camera through a pixel, with unit view depth.
fn view_ray(p: vec2<i32>) -> vec3<f32> {
    let pixel = vec2<f32>(p) + 0.5 + params.jitter;
    let ndc = pixel / vec2<f32>(params.size) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    return params.forward.xyz + params.right.xyz * ndc.x + params.up.xyz * ndc.y;
}

fn world_position(p: vec2<i32>, depth: f32) -> vec3<f32> {
    return params.camera_position.xyz + view_ray(p) * depth;
}

// The surface a filter is centred on.
struct Centre {
    normal: vec3<f32>,
    position: vec3<f32>,
    plane_tolerance: f32,
    depth: f32,
    flags: u32,
};

fn centre_of(p: vec2<i32>, texel: GBuffer) -> Centre {
    return Centre(octahedral_decode(texel.normal), world_position(p, texel.depth), 0.004 * texel.depth + 1.0e-4,
        texel.depth, texel.object_id & ID_FLAGS);
}

// How much a neighbour belongs to the same surface.
fn surface_weight(centre: Centre, q: vec2<i32>, texel: GBuffer) -> f32 {
    if (texel.object_id == 0u || (texel.object_id & ID_FLAGS) != centre.flags) { return 0.0; }
    let facing = max(dot(centre.normal, octahedral_decode(texel.normal)), 0.0);
    // What is seen through glass is not laid out in space the way it looks, so
    // its plane says nothing.
    if ((centre.flags & ID_THROUGH) != 0u) {
        return pow(facing, 64.0) * exp(-abs(texel.depth - centre.depth) / (0.05 * centre.depth));
    }
    let off_plane = abs(dot(centre.normal, world_position(q, texel.depth) - centre.position));
    return pow(facing, 64.0) * exp(-off_plane / centre.plane_tolerance);
}

// ---- Temporal accumulation ------------------------------------------------

struct Reprojected {
    diffuse: vec4<f32>,
    specular: vec4<f32>,
    diffuse_fast: vec3<f32>,
    specular_fast: vec3<f32>,
    moments: vec4<f32>,
    weight: f32,
};

fn add_tap(sum: ptr<function, Reprojected>, q: vec2<i32>, weight: f32, texel: GBuffer) {
    if (weight <= 0.0 || !on_screen(q)) { return; }
    let old = history_before[index_of(q)];
    if (old.object_id != texel.object_id) { return; }
    // Curved glass bends where things appear to be from frame to frame.
    let through = (texel.object_id & ID_THROUGH) != 0u;
    if (dot(octahedral_decode(old.normal), octahedral_decode(texel.normal)) < select(0.9, 0.7, through)) { return; }
    if (abs(old.depth - texel.previous_depth) > select(0.1, 0.25, through) * texel.previous_depth) { return; }
    (*sum).diffuse += unpack4(old.diffuse) * weight;
    (*sum).specular += unpack4(old.specular) * weight;
    (*sum).diffuse_fast += unpack4(old.diffuse_fast).rgb * weight;
    (*sum).specular_fast += unpack4(old.specular_fast).rgb * weight;
    (*sum).moments += old.moments * weight;
    (*sum).weight += weight;
}

fn reproject(pixel: vec2<i32>, texel: GBuffer) -> Reprojected {
    var sum: Reprojected;
    if (params.history_valid == 0u) { return sum; }
    let at = vec2<f32>(pixel) + texel.motion;
    if (any(at < vec2<f32>(-1.0)) || any(at > vec2<f32>(params.size))) { return sum; }
    let base = vec2<i32>(floor(at));
    let f = at - floor(at);
    add_tap(&sum, base, (1.0 - f.x) * (1.0 - f.y), texel);
    add_tap(&sum, base + vec2<i32>(1, 0), f.x * (1.0 - f.y), texel);
    add_tap(&sum, base + vec2<i32>(0, 1), (1.0 - f.x) * f.y, texel);
    add_tap(&sum, base + vec2<i32>(1, 1), f.x * f.y, texel);
    // Thin features and silhouettes: any matching pixel nearby will do.
    if (sum.weight < 0.01) {
        sum = Reprojected();
        let nearest = vec2<i32>(round(at));
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) { add_tap(&sum, nearest + vec2<i32>(x, y), 1.0, texel); }
        }
    }
    if (sum.weight > 0.0) {
        let scale = 1.0 / sum.weight;
        sum.diffuse *= scale;
        sum.specular *= scale;
        sum.diffuse_fast *= scale;
        sum.specular_fast *= scale;
        sum.moments *= scale;
    }
    return sum;
}

// How this frame's light compares with the history, in standard deviations.
// One sample says nothing, so the mean of a neighbourhood of this frame's
// samples is held against the mean of the history there. The answer barely
// differs between neighbouring pixels, so it is worked out once per block.
fn lighting_change(pixel: vec2<i32>, texel: GBuffer) -> f32 {
    let shift = vec2<i32>(round(texel.motion));
    var count = 0.0;
    var now = 0.0;
    var before = 0.0;
    var noise = 0.0;
    for (var y = -3; y <= 3; y++) {
        for (var x = -3; x <= 3; x++) {
            let q = pixel + vec2<i32>(x, y) * 2;
            let p = q + shift;
            if (!on_screen(q) || !on_screen(p)) { continue; }
            let old = history_before[index_of(p)];
            if (old.object_id != texel.object_id || gbuffer[index_of(q)].object_id != texel.object_id) { continue; }
            let fresh = signals[index_of(q)];
            let value = luminance(fresh.diffuse.rgb + fresh.specular.rgb);
            now += value;
            before += luminance(unpack4(old.diffuse).rgb + unpack4(old.specular).rgb);
            noise += max(old.moments.y - old.moments.x * old.moments.x, 0.0)
                + max(old.moments.w - old.moments.z * old.moments.z, 0.0);
            count += 1.0;
        }
    }
    if (count < 8.0) { return 0.0; }
    let error = sqrt(noise / count / count) + 0.02 * before / count + 1.0e-4;
    return clamp((abs(now - before) / count / error - 2.0) / 2.0, 0.0, 1.0);
}

fn blocks() -> vec2<u32> { return (params.size + BLOCK - 1u) / BLOCK; }

@compute @workgroup_size(8, 8, 1)
fn light_change(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= blocks())) { return; }
    let block = id.y * blocks().x + id.x;
    var result = vec2<f32>(0.0);
    if (params.history_valid != 0u) {
        let pixel = vec2<i32>(min(id.xy * BLOCK + BLOCK / 2u, params.size - 1u));
        let texel = gbuffer[index_of(pixel)];
        if (texel.object_id != 0u) {
            result.x = lighting_change(pixel, texel);
        }
        var met = 0.0;
        let first = id.xy * BLOCK;
        let end = min(first + BLOCK, params.size);
        for (var y = first.y; y < end.y; y++) {
            for (var x = first.x; x < end.x; x++) { met += signals[y * params.size.x + x].diffuse.w; }
        }
        // Remembered for a while: where a shadow has just left, no ray meets
        // the object any more, but the history is still dark.
        result.y = max(met / f32(BLOCK * BLOCK), changes[block].y * 0.95);
    }
    changes[block] = result;
}

// Blended between block centres, so that block edges do not show.
fn change_at(pixel: vec2<i32>) -> vec2<f32> {
    let at = (vec2<f32>(pixel) + 0.5) / f32(BLOCK) - 0.5;
    let base = vec2<i32>(floor(at));
    let f = at - floor(at);
    let last = vec2<i32>(blocks()) - 1;
    var value = array<vec2<f32>, 4>();
    for (var i = 0; i < 4; i++) {
        let q = clamp(base + vec2<i32>(i & 1, i >> 1), vec2<i32>(0), last);
        value[i] = changes[u32(q.y) * blocks().x + u32(q.x)];
    }
    return mix(mix(value[0], value[1], f.x), mix(value[2], value[3], f.x), f.y);
}

// Reflections and glass: sharp enough that noise shows as sparkles and that
// their content does not move with their surface.
fn is_glossy(texel: GBuffer) -> bool {
    return (texel.object_id & ID_GLASS) != 0u
        || ((texel.object_id & ID_THROUGH) == 0u && unpack4x8unorm(texel.albedo_roughness).a < 0.3);
}

fn screen_position(m: mat4x4<f32>, p: vec3<f32>) -> vec2<f32> {
    let clip = m * vec4<f32>(p, 1.0);
    return (clip.xy / max(clip.w, 1.0e-4) * vec2<f32>(0.5, -0.5) + 0.5) * vec2<f32>(params.size);
}

// How sharply the surface bends here, as one over its radius.
fn curvature(pixel: vec2<i32>, texel: GBuffer) -> f32 {
    let normal = octahedral_decode(texel.normal);
    let position = world_position(pixel, texel.depth);
    var result = 1.0e4;
    var found = false;
    for (var i = 0; i < 4; i++) {
        let q = pixel + vec2<i32>(select(-2, 2, (i & 1) != 0), 0) * i32(i < 2)
            + vec2<i32>(0, select(-2, 2, (i & 1) != 0)) * i32(i >= 2);
        if (!on_screen(q)) { continue; }
        let other = gbuffer[index_of(q)];
        if (other.object_id != texel.object_id) { continue; }
        let apart = length(world_position(q, other.depth) - position);
        result = min(result, length(octahedral_decode(other.normal) - normal) / max(apart, 1.0e-5));
        found = true;
    }
    return select(0.0, result, found);
}

// How far behind the surface a reflection appears: the reflected distance for
// a flat mirror, much less for a convex one.
fn reflection_depth(pixel: vec2<i32>, texel: GBuffer) -> f32 {
    let travelled = signals[index_of(pixel)].specular.w;
    return travelled / (1.0 + 2.0 * travelled * curvature(pixel, texel));
}

// Motion of what a surface reflects: its own, plus how much further the image
// behind it shifts than the surface does when the camera moves.
fn reflection_motion(pixel: vec2<i32>, texel: GBuffer) -> vec2<f32> {
    let surface = world_position(pixel, texel.depth);
    let image = surface + normalize(surface - params.camera_position.xyz) * reflection_depth(pixel, texel);
    let shift = screen_position(params.previous_view_proj, image) - screen_position(params.view_proj, image);
    let own = screen_position(params.previous_view_proj, surface) - screen_position(params.view_proj, surface);
    return texel.motion + shift - own;
}

// Caps a reflection sample far brighter than all its neighbours' on the same
// object. This loses a little light, so only glossy pixels do it.
fn clamp_sparkle(pixel: vec2<i32>, object_id: u32, value: vec3<f32>) -> vec3<f32> {
    var bound = 0.0;
    var found = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = pixel + vec2<i32>(x, y);
            if ((x == 0 && y == 0) || !on_screen(q) || gbuffer[index_of(q)].object_id != object_id) { continue; }
            bound = max(bound, luminance(signals[index_of(q)].specular.rgb));
            found += 1.0;
        }
    }
    if (found < 3.0) { return value; }
    return value * min(1.0, SPARKLE_BOUND * bound / max(luminance(value), 1.0e-6));
}

@compute @workgroup_size(8, 8, 1)
fn temporal(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.size)) { return; }
    let pixel = vec2<i32>(id.xy);
    let index = index_of(pixel);
    let texel = gbuffer[index];
    var next: History;
    next.object_id = texel.object_id;
    next.normal = texel.normal;
    next.depth = texel.depth;
    if (texel.object_id != 0u) {
        let glossy = is_glossy(texel);
        let diffuse = signals[index].diffuse.rgb;
        var specular = signals[index].specular.rgb;
        if (glossy) { specular = clamp_sparkle(pixel, texel.object_id, specular); }
        var old = reproject(pixel, texel);
        var valid = old.weight > 0.0;
        // A glossy surface's reflection has its own history, found where the
        // reflected image was rather than where the surface was.
        var followed = false;
        if (glossy && (texel.object_id & ID_FLAGS) == 0u && params.camera_moved != 0u) {
            var reflection = texel;
            reflection.motion = reflection_motion(pixel, texel);
            let image = reproject(pixel, reflection);
            if (image.weight > 0.0) {
                followed = true;
                if (!valid) { old = image; valid = true; }
                old.specular = image.specular;
                old.specular_fast = image.specular_fast;
                old.moments = vec4<f32>(old.moments.xy, image.moments.zw);
            }
        }

        let roughness = unpack4x8unorm(texel.albedo_roughness).a;
        let glass = (texel.object_id & ID_GLASS) != 0u;
        let change = change_at(pixel);
        var drifting = smoothstep(0.003, 0.025, change.y);
        drifting = max(drifting, change.x);
        if (params.lights_changed != 0u) { drifting = 1.0; }
        let limit = mix(MAX_HISTORY, CHANGING_HISTORY, drifting);
        var diffuse_limit = limit;
        var specular_limit = limit;
        if (params.camera_moved != 0u || dot(texel.motion, texel.motion) > 1.0e-4) {
            let sharpness = select(1.0 - smoothstep(0.1, 0.5, roughness), 1.0, glass);
            let short = select(SHARP_HISTORY, FOLLOWED_HISTORY, followed);
            specular_limit = min(limit, mix(MAX_HISTORY, short, sharpness));
            if ((texel.object_id & ID_THROUGH) != 0u) { diffuse_limit = min(limit, FOLLOWED_HISTORY); }
        }
        var keep = 1.0;
        if (valid) { keep = min(1.0 - change.x, 1.0 - params.light_change); }
        let diffuse_length = select(1.0, min(old.diffuse.a, diffuse_limit) * keep + 1.0, valid);
        let specular_length = select(1.0, min(old.specular.a, specular_limit - 1.0) * keep + 1.0, valid);
        let a = 1.0 / diffuse_length;
        let b = 1.0 / specular_length;
        let fast_a = max(max(a, 1.0 / FAST_HISTORY), 1.0 - keep);
        let fast_b = max(max(b, 1.0 / FAST_HISTORY), 1.0 - keep);

        next.diffuse = pack4(vec4<f32>(mix(old.diffuse.rgb, diffuse, a), diffuse_length));
        next.specular = pack4(vec4<f32>(mix(old.specular.rgb, specular, b), specular_length));
        next.diffuse_fast = pack4(vec4<f32>(mix(old.diffuse_fast, diffuse, fast_a), 0.0));
        next.specular_fast = pack4(vec4<f32>(mix(old.specular_fast, specular, fast_b), 0.0));
        let l = luminance(diffuse);
        let s = luminance(specular);
        next.moments = vec4<f32>(mix(old.moments.xy, vec2<f32>(l, l * l), a), mix(old.moments.zw, vec2<f32>(s, s * s), b));
    }
    history[index] = next;
}

// ---- History clamping and variance ----------------------------------------

@compute @workgroup_size(8, 8, 1)
fn variance(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.size)) { return; }
    let pixel = vec2<i32>(id.xy);
    let index = index_of(pixel);
    let texel = gbuffer[index];
    if (texel.object_id == 0u) {
        filter_out[index] = Filtered();
        return;
    }
    // A long history has its own statistics and was not cut short by any
    // change, so the neighbourhood has nothing to add. This is most of a still
    // image.
    let length = min(unpack4(history[index].diffuse).a, unpack4(history[index].specular).a);
    if (length > SKIP_HISTORY) {
        let m = history[index].moments;
        let d = unpack4(history[index].diffuse);
        let s = unpack4(history[index].specular);
        let variance = max(m.yw - m.xz * m.xz, vec2<f32>(0.0)) / min(vec2<f32>(d.a, s.a), vec2<f32>(24.0));
        filter_out[index] = Filtered(pack4(vec4<f32>(d.rgb, variance.x)), pack4(vec4<f32>(s.rgb, variance.y)));
        return;
    }
    let centre = centre_of(pixel, texel);
    var total = 0.0;
    var d1 = vec3<f32>(0.0);
    var d2 = vec3<f32>(0.0);
    var s1 = vec3<f32>(0.0);
    var s2 = vec3<f32>(0.0);
    var moments = vec4<f32>(0.0);
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let q = pixel + vec2<i32>(x, y);
            if (!on_screen(q)) { continue; }
            let w = surface_weight(centre, q, gbuffer[index_of(q)]);
            if (w <= 0.0) { continue; }
            let other = index_of(q);
            let d = unpack4(history[other].diffuse_fast).rgb;
            let s = unpack4(history[other].specular_fast).rgb;
            d1 += d * w;
            d2 += d * d * w;
            s1 += s * w;
            s2 += s * s * w;
            moments += history[other].moments * w;
            total += w;
        }
    }
    let scale = 1.0 / max(total, 1.0e-6);
    d1 *= scale;
    s1 *= scale;
    moments *= scale;
    let d_sigma = sqrt(max(d2 * scale - d1 * d1, vec3<f32>(0.0)));
    let s_sigma = sqrt(max(s2 * scale - s1 * s1, vec3<f32>(0.0)));

    var diffuse = unpack4(history[index].diffuse);
    var specular = unpack4(history[index].specular);
    // Where the long history has drifted from what recent frames show, the
    // lighting changed: follow the recent frames.
    // A long history knows better than a few recent frames, so it is only held
    // close to them where something has cut it short.
    let strictness = select(6.0, 2.0, diffuse.a <= CHANGING_HISTORY + 1.0);
    if (total > 1.5) {
        diffuse = vec4<f32>(clamp(diffuse.rgb, d1 - strictness * d_sigma, d1 + strictness * d_sigma), diffuse.a);
        specular = vec4<f32>(clamp(specular.rgb, s1 - strictness * s_sigma, s1 + strictness * s_sigma), specular.a);
        // Only this pixel reads its own long history, so writing it is safe.
        history[index].diffuse = pack4(diffuse);
        history[index].specular = pack4(specular);
    }

    // Variance of the accumulated value. A young history has too few frames to
    // tell, so its neighbours stand in.
    var own = history[index].moments;
    if (diffuse.a < 4.0) { own = vec4<f32>(moments.xy, own.zw); }
    if (specular.a < 4.0) { own = vec4<f32>(own.xy, moments.zw); }
    let d_variance = max(own.y - own.x * own.x, 0.0) / min(diffuse.a, 24.0) * select(1.0, 4.0 / diffuse.a, diffuse.a < 4.0);
    let s_variance = max(own.w - own.z * own.z, 0.0) / min(specular.a, 24.0) * select(1.0, 4.0 / specular.a, specular.a < 4.0);
    filter_out[index] = Filtered(
        pack4(vec4<f32>(diffuse.rgb, d_variance)),
        pack4(vec4<f32>(specular.rgb, s_variance)),
    );
}

// ---- Edge-avoiding a-trous wavelet filter ---------------------------------

@compute @workgroup_size(8, 8, 1)
fn atrous(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.size)) { return; }
    let pixel = vec2<i32>(id.xy);
    let index = index_of(pixel);
    let texel = gbuffer[index];
    let input = filter_in[index];
    if (texel.object_id == 0u) {
        filter_out[index] = input;
        return;
    }
    let diffuse = unpack4(input.diffuse);
    let specular = unpack4(input.specular);

    // The variance itself is noisy, so it is smoothed before it steers.
    var blurred = vec2<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(pixel + vec2<i32>(x, y), vec2<i32>(0), vec2<i32>(params.size) - 1);
            let w = (0.5 - 0.25 * f32(abs(x))) * (0.5 - 0.25 * f32(abs(y)));
            let v = filter_in[index_of(q)];
            blurred += vec2<f32>(unpack4(v.diffuse).a, unpack4(v.specular).a) * w;
        }
    }
    let d_sigma = 4.0 * sqrt(max(blurred.x, 0.0)) + 1.0e-3;
    let s_sigma = 4.0 * sqrt(max(blurred.y, 0.0)) + 1.0e-3;

    // Reflections sharper than the filter would be smeared by it.
    let roughness = unpack4x8unorm(texel.albedo_roughness).a;
    let glass = (texel.object_id & ID_GLASS) != 0u;
    // Elsewhere as wide as the blur of the reflection itself, which grows with
    // roughness and with how far the reflected surface is.
    var widest = 8u;
    if (glass) {
        widest = 1u;
    } else if ((texel.object_id & ID_THROUGH) == 0u && roughness < 0.3) {
        let behind = reflection_depth(pixel, texel);
        let focal = f32(params.size.y) / (2.0 * length(params.up.xyz));
        let footprint = 2.0 * roughness * roughness * behind / (texel.depth + behind) * focal;
        widest = u32(clamp(footprint, 1.0, 8.0));
    }
    if (!glass && is_glossy(texel) && unpack4(history_before[index].specular).a < 24.0) { widest = max(widest, 2u); }
    let filter_specular = iteration.step <= widest;

    let centre = centre_of(pixel, texel);
    var d_sum = diffuse.rgb;
    var d_var = diffuse.a;
    var d_total = 1.0;
    var s_sum = specular.rgb;
    var s_var = specular.a;
    var s_total = 1.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if (x == 0 && y == 0) { continue; }
            let q = pixel + vec2<i32>(x, y) * i32(iteration.step);
            if (!on_screen(q)) { continue; }
            let other = gbuffer[index_of(q)];
            let kernel = select(0.25, 0.5, x == 0 || y == 0);
            let w = kernel * surface_weight(centre, q, other);
            if (w <= 1.0e-6) { continue; }
            let v = filter_in[index_of(q)];
            let d = unpack4(v.diffuse);
            let wd = w * exp(-abs(luminance(d.rgb) - luminance(diffuse.rgb)) / d_sigma);
            d_sum += d.rgb * wd;
            d_var += d.a * wd * wd;
            d_total += wd;
            if (filter_specular) {
                let s = unpack4(v.specular);
                let rough = abs(unpack4x8unorm(other.albedo_roughness).a - roughness);
                let ws = w * exp(-abs(luminance(s.rgb) - luminance(specular.rgb)) / s_sigma - rough * 20.0);
                s_sum += s.rgb * ws;
                s_var += s.a * ws * ws;
                s_total += ws;
            }
        }
    }
    let result = Filtered(
        pack4(vec4<f32>(d_sum / d_total, d_var / (d_total * d_total))),
        pack4(vec4<f32>(s_sum / s_total, s_var / (s_total * s_total))),
    );
    filter_out[index] = result;
    // The first, narrowest result is what the next frame builds on.
    if (iteration.feedback != 0u) {
        history[index].diffuse = pack4(vec4<f32>(d_sum / d_total, unpack4(history[index].diffuse).a));
        if (!is_glossy(texel)) { history[index].specular = pack4(vec4<f32>(s_sum / s_total, unpack4(history[index].specular).a)); }
    }
}

// ---- Composite and temporal anti-aliasing ---------------------------------

fn composed(p: vec2<i32>) -> vec3<f32> {
    let index = index_of(p);
    let texel = gbuffer[index];
    var color = signals[index].emission.rgb;
    if (texel.object_id != 0u) {
        let encoded = unpack4x8unorm(texel.albedo_roughness).rgb;
        let value = filter_in[index];
        color += unpack4(value.diffuse).rgb * encoded * encoded + unpack4(value.specular).rgb;
        let ray = view_ray(p);
        // Seen through glass, the depth is the apparent one, not the surface's.
        var distance = length(ray) * texel.depth;
        if ((texel.object_id & ID_THROUGH) != 0u) { distance = signals[index].emission.w; }
        color = view_fog(color, normalize(ray), distance,
            params.fog, params.fog_sun_direction, params.fog_sun_color);
    }
    return color;
}

// A space where bright pixels cannot dominate an average, split into
// brightness and two colour differences so that clamping is tight.
fn compress(c: vec3<f32>) -> vec3<f32> {
    let t = c / (1.0 + luminance(c));
    return vec3<f32>(
        dot(t, vec3<f32>(0.25, 0.5, 0.25)),
        dot(t, vec3<f32>(0.5, 0.0, -0.5)),
        dot(t, vec3<f32>(-0.25, 0.5, -0.25)),
    );
}

fn expand(c: vec3<f32>) -> vec3<f32> {
    let t = max(vec3<f32>(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z), vec3<f32>(0.0));
    return t / max(1.0 - luminance(t), 1.0e-4);
}

fn catmull_rom(f: f32) -> vec4<f32> {
    return vec4<f32>(
        f * (-0.5 + f * (1.0 - 0.5 * f)),
        1.0 + f * f * (-2.5 + 1.5 * f),
        f * (0.5 + f * (2.0 - 1.5 * f)),
        f * f * (-0.5 + 0.5 * f),
    );
}

// Sharper than bilinear, so the image does not blur more with every frame of motion.
fn sample_image_before(at: vec2<f32>) -> vec3<f32> {
    let base = vec2<i32>(floor(at));
    let wx = catmull_rom(at.x - floor(at.x));
    let wy = catmull_rom(at.y - floor(at.y));
    var sum = vec3<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let q = clamp(base + vec2<i32>(x - 1, y - 1), vec2<i32>(0), vec2<i32>(params.size) - 1);
            sum += unpack4(image_before[index_of(q)]).rgb * (wx[x] * wy[y]);
        }
    }
    return max(sum, vec3<f32>(0.0));
}

@compute @workgroup_size(8, 8, 1)
fn composite(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.size)) { return; }
    let pixel = vec2<i32>(id.xy);
    let index = index_of(pixel);
    let current = composed(pixel);

    var color = current;
    let at = vec2<f32>(pixel) + gbuffer[index].motion;
    if (params.history_valid != 0u && all(at >= vec2<f32>(0.0)) && all(at <= vec2<f32>(params.size) - 1.0)) {
        var m1 = vec3<f32>(0.0);
        var m2 = vec3<f32>(0.0);
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let q = clamp(pixel + vec2<i32>(x, y), vec2<i32>(0), vec2<i32>(params.size) - 1);
                let c = compress(composed(q));
                m1 += c;
                m2 += c * c;
            }
        }
        m1 /= 9.0;
        let sigma = sqrt(max(m2 / 9.0 - m1 * m1, vec3<f32>(0.0)));
        let old = clamp(compress(sample_image_before(at)), m1 - 1.25 * sigma, m1 + 1.25 * sigma);
        color = expand(mix(old, compress(current), 0.1));
    }
    // A single NaN would stay in the history forever.
    if (!all(color >= vec3<f32>(0.0)) || !all(color < vec3<f32>(1.0e8))) { color = vec3<f32>(0.0); }
    image[index] = pack4(vec4<f32>(color, 1.0));
    output[index] = vec4<f32>(color, 1.0);
}
