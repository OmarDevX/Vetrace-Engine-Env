enable wgpu_ray_query;
enable wgpu_binding_array;

// Unidirectional path tracer with next-event estimation.
//
// Lighting units match the engine's raster materials: Lambert `base / pi`, GGX
// specular with F0 0.04 for dielectrics, and `color * intensity / d^2` lights.

// Whether to write `signals`. A pipeline constant, so that reference renders do
// not pay for the bookkeeping inside the path loop.
override SPLIT_SIGNALS: bool = false;
// Set for denoised frames, which follow glass and mirrors, trace both sides of
// glass and note what moved. A constant, so that the other modes' pipelines
// carry none of it: branching at run time slowed them down.
override DENOISING: bool = false;
// Set when photons bring the light that glass and mirrors focus.
override CAUSTICS: bool = false;
// Set to look bounced light up, and to remember it.
override LIGHT_CACHE: bool = false;

const PI: f32 = 3.14159265359;
const T_MAX: f32 = 1.0e9;

const RAY_FLAG_NONE: u32 = 0x0u;
const RAY_FLAG_TERMINATE_ON_FIRST_HIT: u32 = 0x4u;
const KIND_NONE: u32 = 0u;
const KIND_TRIANGLE: u32 = 1u;

// TLAS masks. Custom-shader objects are rasterized over the traced image, so
// camera rays skip them while shadows and bounces still see their fallback.
const MASK_CAMERA: u32 = 0x1u;
const MASK_SHADOWS: u32 = 0x4u;
const MASK_ALL: u32 = 0xffu;

const FLAG_DOUBLE_SIDED: u32 = 1u;
const FLAG_GLASS: u32 = 2u;
const FLAG_THIN: u32 = 4u;
const FLAG_ALPHA_MASK: u32 = 8u;
const FLAG_ALPHA_BLEND: u32 = 16u;
// Turned towards the camera, which its light must not depend on.
const FLAG_BILLBOARD: u32 = 32u;
// Vertex colors tint the emission as well.
const FLAG_TINTED_GLOW: u32 = 64u;
// Photons carry the light that it bends or mirrors.
const FLAG_CAUSTIC: u32 = 128u;
// A negative scale turned it inside out, so its triangles go around the other way.
const FLAG_FLIPPED: u32 = 256u;

const LIGHT_DIRECTIONAL: u32 = 0u;
const LIGHT_POINT: u32 = 1u;
const LIGHT_SPOT: u32 = 2u;

struct Globals {
    inverse_view_proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    camera_position: vec4<f32>,
    background: vec4<f32>,          // rgb, w: sky light scale for bounces
    environment: vec4<f32>,         // x transition, y intensity, z rotation, w mode
    sun_direction: vec4<f32>,       // xyz to the sun of the sky, w radius
    sun_radiance: vec4<f32>,
    size: vec2<u32>,
    sample_index: u32,
    samples_per_frame: u32,
    max_bounces: u32,
    light_count: u32,
    emitter_count: u32,
    seed: u32,
    sun_radius: f32,
    light_radius: f32,
    clamp_indirect: f32,
    environment_draw_sky: u32,
    previous_view_proj: mat4x4<f32>,
    previous_camera: vec3<f32>,
    // One bit for each of the first 32 lights.
    moved_lights: u32,
    // Denoising: every sample and the G-buffer go through this point of the
    // pixel, and anti-aliasing comes from moving it between frames.
    jitter: vec2<f32>,
    // 1 for our denoiser, 2 for DLSS, 0 for neither.
    fixed_jitter: u32,
    beam_count: u32,
    // Width of the smallest cells that collect photons, at a distance of 1, and of the
    // largest ones.
    caustic_cell_angle: f32,
    caustic_cell_size: f32,
    // Share of the light they keep each frame, and what turns it into an average.
    caustic_kept: f32,
    caustic_scale: f32,
    // Width of what a pixel shows at a distance of 1. With 0, what the camera sees has
    // its full textures.
    pixel_angle: f32,
    // Width of the cells that remember light, at a distance of 1.
    light_cell_angle: f32,
    // Share of it that they keep each frame.
    light_kept: f32,
    // How many photons should fall into a cell each frame.
    photons_per_cell: f32,
    // From the middle of the lens to its right and upper edge. w: the depth that is sharp,
    // or 0 without a lens.
    lens_right: vec4<f32>,
    lens_up: vec4<f32>,
};

// Where each TLAS instance was in the previous frame.
struct Motion {
    // Rows of the previous object-to-world matrix.
    previous_object_to_world: mat3x4<f32>,
    previous_first_vertex: u32,
    object_id: u32,
    moved: u32,
};

// The surface behind each pixel centre.
struct GBuffer {
    normal: u32,            // octahedral, 2x16 snorm
    depth: f32,             // view depth, 0 for sky
    albedo_roughness: u32,  // 4x8 unorm, albedo stored as its square root
    object_id: u32,         // 0 for sky; see ID_GLASS and ID_THROUGH
    motion: vec2<f32>,      // previous minus current position, in pixels
    previous_depth: f32,    // view depth the surface had in the previous frame
    // For denoised frames only:
    specular_f0: u32,       // 4x8 unorm, stored as its square root
    specular_motion: u32,   // that of what a shiny surface reflects, 2x16 float
    moving_shadow: f32,     // share of the samples in the shadow of something that moved
};

// This frame's light, split for filtering. The pixel's radiance before fog is
// diffuse * albedo + specular + emission.
struct Signals {
    diffuse: vec4<f32>,     // divided by the surface albedo; w: met a mover
    specular: vec4<f32>,    // w: distance travelled from the first surface
    emission: vec4<f32>,    // light seen directly: emitters and sky; w: distance to what is seen
};

struct Instance {
    base_color: vec3<f32>,
    alpha: f32,
    emissive: vec3<f32>,
    roughness: f32,
    uv_scale: vec2<f32>,
    metallic: f32,
    normal_scale: f32,
    first_vertex: u32,
    first_index: u32,
    flags: u32,
    alpha_cutoff: f32,
    base_texture: i32,
    normal_texture: i32,
    metallic_roughness_texture: i32,
    emissive_texture: i32,
    ior: f32,
    // Area density with which NEE picks points on this emitter, 0 if it is not
    // one of `emitters`.
    light_pdf: f32,
    _pad: vec2<f32>,
};

struct Vertex {
    px: f32, py: f32, pz: f32,
    normal: u32,
    uv: vec2<f32>,
    tangent: u32,
    color: u32,
};

struct Light {
    position: vec3<f32>,
    kind: u32,
    radiance: vec3<f32>,
    range: f32,
    direction: vec3<f32>,
    cos_inner: f32,
    cos_outer: f32,
    casts_shadows: u32,
    _pad: vec2<f32>,
};

// A glowing object.
struct Emitter {
    object_to_world: mat3x4<f32>,
    instance: u32,
    // Of its mesh, in `emitter_shares`.
    first_share: u32,
    triangles: u32,
    // Cumulative selection probability up to and including this object.
    cdf: f32,
};

struct EmissiveTriangle {
    v0: vec3<f32>,
    instance: u32,
    e1: vec3<f32>,
    primitive: u32,
    e2: vec3<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var scene: acceleration_structure;
@group(0) @binding(2) var<storage, read> instances: array<Instance>;
@group(0) @binding(3) var<storage, read> vertices: array<Vertex>;
@group(0) @binding(4) var<storage, read> indices: array<u32>;
@group(0) @binding(5) var<storage, read> lights: array<Light>;
@group(0) @binding(6) var<storage, read> emitters: array<Emitter>;
@group(0) @binding(7) var<storage, read_write> accumulation: array<vec4<f32>>;
@group(0) @binding(8) var<storage, read_write> scene_depth: array<f32>;
@group(0) @binding(9) var environment_primary: texture_cube<f32>;
@group(0) @binding(10) var environment_secondary: texture_cube<f32>;
@group(0) @binding(11) var environment_sampler: sampler;
@group(0) @binding(12) var<storage, read> motion: array<Motion>;
// For each triangle of a glowing mesh, how much of the mesh's area is in it and those before.
@group(0) @binding(19) var<storage, read> emitter_shares: array<f32>;
@group(0) @binding(13) var<storage, read_write> gbuffer: array<GBuffer>;
@group(0) @binding(14) var<storage, read_write> signals: array<Signals>;

@group(1) @binding(0) var material_textures: binding_array<texture_2d<f32>>;
@group(1) @binding(1) var material_sampler: sampler;

// ---- Random numbers ------------------------------------------------------

var<private> rng_state: u32;

fn pcg(value: u32) -> u32 {
    let state = value * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn seed_rng(pixel: vec2<u32>, sample: u32) {
    rng_state = pcg(pixel.x + pcg(pixel.y + pcg(sample + pcg(globals.seed))));
}

fn random() -> f32 {
    rng_state = rng_state * 747796405u + 2891336453u;
    let word = ((rng_state >> ((rng_state >> 28u) + 4u)) ^ rng_state) * 277803737u;
    return f32(((word >> 22u) ^ word) >> 8u) * (1.0 / 16777216.0);
}

fn random2() -> vec2<f32> {
    let x = random();
    return vec2<f32>(x, random());
}

// The same random numbers for a whole workgroup. A graphics card runs its paths side by side
// and is done with the longest. So either all of them go on or none, and they look for light
// in the same part of the memory.
var<private> together: vec2<f32>;

fn stay_together(workgroup: vec2<u32>, sample: u32) {
    seed_rng(workgroup, ~sample);
    together = random2();
}

// ---- Math ----------------------------------------------------------------

fn luminance(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }

fn max_component(c: vec3<f32>) -> f32 { return max(c.x, max(c.y, c.z)); }

// Orthonormal basis around n (Duff et al. 2017).
fn basis(n: vec3<f32>) -> mat3x3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return mat3x3<f32>(
        vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x),
        vec3<f32>(b, s + n.y * n.y * a, -n.y),
        n,
    );
}

// Points that are close in the square stay close (Shirley and Chiu's mapping).
fn sample_disk(u: vec2<f32>) -> vec2<f32> {
    let p = u * 2.0 - 1.0;
    let wide = abs(p.x) > abs(p.y);
    let r = select(p.y, p.x, wide);
    if (r == 0.0) { return vec2<f32>(0.0); }
    let phi = select(0.5 * PI - 0.25 * PI * p.x / r, 0.25 * PI * p.y / r, wide);
    return r * vec2<f32>(cos(phi), sin(phi));
}

// Move a hit point off its surface by a few ULPs (Ray Tracing Gems, ch. 6), so
// rays do not hit the triangle they left and nothing depends on scene scale.
fn offset_origin(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let of_i = vec3<i32>(256.0 * n);
    let p_i = bitcast<vec3<f32>>(bitcast<vec3<i32>>(p) + select(of_i, -of_i, p < vec3<f32>(0.0)));
    return select(p_i, p + n * (1.0 / 65536.0), abs(p) < vec3<f32>(1.0 / 32.0));
}

fn power_heuristic(a: f32, b: f32) -> f32 {
    let a2 = a * a;
    return a2 / max(a2 + b * b, 1.0e-20);
}

fn range_attenuation(distance: f32, range: f32) -> f32 {
    if (range <= 0.0) { return 1.0; }
    let x = clamp(1.0 - distance / max(range, 0.0001), 0.0, 1.0);
    return x * x;
}

// ---- Sky -----------------------------------------------------------------

fn sample_environment(direction: vec3<f32>) -> vec3<f32> {
    let s = sin(globals.environment.z);
    let c = cos(globals.environment.z);
    let d = vec3<f32>(direction.x * c - direction.z * s, direction.y, direction.x * s + direction.z * c);
    let primary = textureSampleLevel(environment_primary, environment_sampler, d, 0.0).rgb;
    let secondary = textureSampleLevel(environment_secondary, environment_sampler, d, 0.0).rgb;
    let t = clamp(globals.environment.x, 0.0, 1.0);
    return mix(primary, secondary, t * t * (3.0 - 2.0 * t)) * globals.environment.y;
}

fn sky_radiance(direction: vec3<f32>, camera_ray: bool) -> vec3<f32> {
    if (globals.environment.w > 0.5 && (!camera_ray || globals.environment_draw_sky != 0u)) {
        return sample_environment(direction) * select(globals.background.w, 1.0, camera_ray);
    }
    return globals.background.rgb * select(globals.background.w, 1.0, camera_ray);
}

// The sun's disc, cut off where it has set. Only for rays that light sampling
// did not stand in for.
fn sun_disc(direction: vec3<f32>) -> vec3<f32> {
    let radius = globals.sun_direction.w;
    let half_chord = 0.5 * length(direction - globals.sun_direction.xyz);
    let seen = radius > 0.0 && half_chord < sin(radius * 0.5) && direction.y > -0.008;
    return select(vec3<f32>(0.0), globals.sun_radiance.rgb, seen);
}

// ---- Geometry ------------------------------------------------------------

fn vertex_position(v: Vertex) -> vec3<f32> { return vec3<f32>(v.px, v.py, v.pz); }

fn octahedral_encode(normal: vec3<f32>) -> u32 {
    let n = normal / max(abs(normal.x) + abs(normal.y) + abs(normal.z), 1.0e-20);
    let folded = (vec2<f32>(1.0) - abs(n.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), n.xy >= vec2<f32>(0.0));
    return pack2x16snorm(select(folded, n.xy, n.z >= 0.0));
}

fn octahedral_decode(packed: u32) -> vec3<f32> {
    let e = unpack2x16snorm(packed);
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

fn triangle_indices(instance: Instance, primitive: u32) -> vec3<u32> {
    let first = instance.first_index + primitive * 3u;
    return vec3<u32>(indices[first], indices[first + 1u], indices[first + 2u]) + vec3<u32>(instance.first_vertex);
}

// Out of the front of a triangle with these edges.
fn front_normal(instance: Instance, e1: vec3<f32>, e2: vec3<f32>) -> vec3<f32> {
    return normalize(cross(e1, e2)) * select(1.0, -1.0, (instance.flags & FLAG_FLIPPED) != 0u);
}

// What a ray looks at widens like a cone: with the pixel, and more after rough
// surfaces, whose light comes from all around. Textures are read as coarsely as that
// allows, which keeps them from flickering and is far quicker.
var<private> cone_width: f32;
var<private> cone_angle: f32;
const ROUGH_CONE: f32 = 0.2;

fn is_blurred() -> bool { return cone_angle > 0.1 * ROUGH_CONE; }

// The finest mip level that is no more than about `texels` wide.
fn level_of_size(index: i32, texels: f32) -> f32 {
    let size = vec2<f32>(textureDimensions(material_textures[index]));
    return max(0.5 * log2(size.x * size.y) - log2(texels), 0.0);
}

// `width` is how much of the texture to average, as a base 2 logarithm. Never so much
// that the parts of a texture atlas mix.
fn sample_material_texture(index: i32, uv: vec2<f32>, width: f32) -> vec4<f32> {
    let level = min(width + level_of_size(index, 1.0), level_of_size(index, 64.0));
    return textureSampleLevel(material_textures[index], material_sampler, uv, level);
}

// Opacity of a candidate hit on a mesh that is not fully opaque.
fn candidate_opacity(instance: Instance, primitive: u32, barycentrics: vec2<f32>) -> f32 {
    let tri = triangle_indices(instance, primitive);
    let w = vec3<f32>(1.0 - barycentrics.x - barycentrics.y, barycentrics.x, barycentrics.y);
    let a = vertices[tri.x];
    let b = vertices[tri.y];
    let c = vertices[tri.z];
    let first = unpack4x8unorm(a.color).a;
    let others = vec2<f32>(unpack4x8unorm(b.color).a, unpack4x8unorm(c.color).a);
    // Exact where all three are the same: a mask's cutoff may be just that.
    var alpha = instance.alpha * (first + dot(barycentrics, others - first));
    if (instance.base_texture >= 0) {
        let uv = (a.uv * w.x + b.uv * w.y + c.uv * w.z) * instance.uv_scale;
        let level = select(0.0, level_of_size(instance.base_texture, 512.0), is_blurred());
        alpha *= textureSampleLevel(material_textures[instance.base_texture], material_sampler, uv, level).a;
    }
    if ((instance.flags & FLAG_ALPHA_MASK) != 0u) {
        return select(0.0, 1.0, alpha >= instance.alpha_cutoff);
    }
    return clamp(alpha, 0.0, 1.0);
}

struct Hit {
    kind: u32,
    t: f32,
    instance: u32,
    primitive: u32,
    barycentrics: vec2<f32>,
    object_to_world: mat4x3<f32>,
    world_to_object: mat4x3<f32>,
};

// The G-buffer ray takes blended surfaces that are mostly opaque instead of
// choosing at random, so its depth, normal and ID do not flicker.
var<private> deterministic_alpha: bool;
// Set when a ray had to choose.
var<private> met_blend: bool;
// Set to stop at every half transparent surface instead. Not at particles, of which
// there may be very many.
var<private> stop_at_layers: bool;

fn is_layer(instance: Instance) -> bool { return (instance.flags & (FLAG_ALPHA_BLEND | FLAG_BILLBOARD)) == FLAG_ALPHA_BLEND; }

fn trace(origin: vec3<f32>, direction: vec3<f32>, mask: u32) -> Hit {
    var query: ray_query;
    rayQueryInitialize(&query, scene, RayDesc(RAY_FLAG_NONE, mask, 0.0, T_MAX, origin, direction));
    while (rayQueryProceed(&query)) {
        let candidate = rayQueryGetCandidateIntersection(&query);
        if (candidate.kind != KIND_TRIANGLE) { continue; }
        let instance = instances[candidate.instance_custom_data];
        met_blend = met_blend || (instance.flags & FLAG_ALPHA_BLEND) != 0u;
        var bar = select(random(), 0.5, deterministic_alpha);
        if (stop_at_layers && is_layer(instance)) { bar = 0.0; }
        // Glass is only non-opaque for shadow rays.
        if ((instance.flags & (FLAG_ALPHA_MASK | FLAG_ALPHA_BLEND)) == 0u
            || bar < candidate_opacity(instance, candidate.primitive_index, candidate.barycentrics)) {
            rayQueryConfirmIntersection(&query);
        }
    }
    let committed = rayQueryGetCommittedIntersection(&query);
    var hit: Hit;
    hit.kind = committed.kind;
    if (committed.kind != KIND_NONE) {
        hit.t = committed.t;
        hit.instance = committed.instance_custom_data;
        hit.primitive = committed.primitive_index;
        hit.barycentrics = committed.barycentrics;
        hit.object_to_world = committed.object_to_world;
        hit.world_to_object = committed.world_to_object;
    }
    return hit;
}

// Set when a ray of the current path met something that moved this frame: the
// denoiser keeps less history where that happens, since the light there is
// changing although the surface is not.
var<private> met_mover: bool;

fn note_mover(instance: u32) {
    if (DENOISING && motion[instance].moved != 0u) { met_mover = true; }
}

// Set when something moving kept light away, or something kept a moving light away.
var<private> met_moving_shadow: bool;

// Fraction of light that gets through. Glass tints instead of blocking, because
// paths don't find the light it bends, and fully black shadows look wrong. The
// exception is glass whose light photons carry.
fn visibility(origin: vec3<f32>, direction: vec3<f32>, distance: f32) -> vec3<f32> {
    var transmitted = vec3<f32>(1.0);
    var query: ray_query;
    rayQueryInitialize(&query, scene, RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT, MASK_SHADOWS, 0.0, distance, origin, direction));
    while (rayQueryProceed(&query)) {
        let candidate = rayQueryGetCandidateIntersection(&query);
        if (candidate.kind != KIND_TRIANGLE) { continue; }
        let instance = instances[candidate.instance_custom_data];
        note_mover(candidate.instance_custom_data);
        if (CAUSTICS && (instance.flags & FLAG_CAUSTIC) != 0u) {
            transmitted = vec3<f32>(0.0);
        } else if ((instance.flags & FLAG_GLASS) != 0u) {
            // Two interfaces per solid object, one per thin pane.
            let tint = clamp(instance.base_color, vec3<f32>(0.0), vec3<f32>(1.0));
            transmitted *= 0.96 * select(sqrt(tint), tint, (instance.flags & FLAG_THIN) != 0u);
        } else {
            let opacity = candidate_opacity(instance, candidate.primitive_index, candidate.barycentrics);
            transmitted *= 1.0 - opacity;
        }
        if (max_component(transmitted) < 0.001) {
            rayQueryConfirmIntersection(&query);
        }
    }
    let committed = rayQueryGetCommittedIntersection(&query);
    if (committed.kind != KIND_NONE) {
        note_mover(committed.instance_custom_data);
        if (DENOISING && motion[committed.instance_custom_data].moved != 0u) { met_moving_shadow = true; }
        return vec3<f32>(0.0);
    }
    return transmitted;
}

struct Surface {
    position: vec3<f32>,
    // Hit point lifted to the smooth surface the vertex normals describe, so
    // low-poly spheres do not get jagged shadow terminators.
    shadow_position: vec3<f32>,
    // Both normals face the incoming ray.
    geometric_normal: vec3<f32>,
    normal: vec3<f32>,
    front_face: bool,
    flags: u32,
    base_color: vec3<f32>,
    metallic: f32,
    alpha: f32, // GGX alpha
    emissive: vec3<f32>,
    ior: f32,
    light_pdf: f32,
};

// `width` is that of the ray's cone where it hit.
fn load_surface(hit: Hit, direction: vec3<f32>, width: f32) -> Surface {
    let instance = instances[hit.instance];
    let tri = triangle_indices(instance, hit.primitive);
    let a = vertices[tri.x];
    let b = vertices[tri.y];
    let c = vertices[tri.z];
    let w = vec3<f32>(1.0 - hit.barycentrics.x - hit.barycentrics.y, hit.barycentrics.x, hit.barycentrics.y);

    let p0 = hit.object_to_world * vec4<f32>(vertex_position(a), 1.0);
    let p1 = hit.object_to_world * vec4<f32>(vertex_position(b), 1.0);
    let p2 = hit.object_to_world * vec4<f32>(vertex_position(c), 1.0);
    // Inverse transpose, written as a row-vector product.
    let normal_matrix = mat3x3<f32>(hit.world_to_object[0], hit.world_to_object[1], hit.world_to_object[2]);
    let n0 = normalize(octahedral_decode(a.normal) * normal_matrix);
    let n1 = normalize(octahedral_decode(b.normal) * normal_matrix);
    let n2 = normalize(octahedral_decode(c.normal) * normal_matrix);

    var surface: Surface;
    surface.position = p0 * w.x + p1 * w.y + p2 * w.z;
    var ng = front_normal(instance, p1 - p0, p2 - p0);
    surface.front_face = dot(ng, direction) < 0.0;
    let side = select(-1.0, 1.0, surface.front_face);
    ng *= side;
    surface.geometric_normal = ng;

    var n = normalize(n0 * w.x + n1 * w.y + n2 * w.z) * side;
    if (dot(n, ng) <= 0.0) { n = ng; }

    // Shadow terminator offset (Hanika, Ray Tracing Gems II, ch. 4).
    let d0 = surface.position - p0;
    let d1 = surface.position - p1;
    let d2 = surface.position - p2;
    surface.shadow_position = surface.position
        - w.x * min(0.0, dot(d0, n0 * side)) * n0 * side
        - w.y * min(0.0, dot(d1, n1 * side)) * n1 * side
        - w.z * min(0.0, dot(d2, n2 * side)) * n2 * side;

    let uv = (a.uv * w.x + b.uv * w.y + c.uv * w.z) * instance.uv_scale;
    let uv1 = (b.uv - a.uv) * instance.uv_scale;
    let uv2 = (c.uv - a.uv) * instance.uv_scale;
    let uv_area = abs(uv1.x * uv2.y - uv1.y * uv2.x);
    let uv_width = 0.5 * log2(max(width * width * uv_area, 1.0e-20) / max(length(cross(p1 - p0, p2 - p0)), 1.0e-20));
    let vertex_color = unpack4x8unorm(a.color).rgb * w.x + unpack4x8unorm(b.color).rgb * w.y + unpack4x8unorm(c.color).rgb * w.z;
    var base = instance.base_color * vertex_color;
    if (instance.base_texture >= 0) {
        base *= sample_material_texture(instance.base_texture, uv, uv_width).rgb;
    }
    var roughness = instance.roughness;
    var metallic = instance.metallic;
    if (instance.metallic_roughness_texture >= 0) {
        let mr = sample_material_texture(instance.metallic_roughness_texture, uv, uv_width);
        roughness *= mr.g;
        metallic *= mr.b;
    }
    var emissive = instance.emissive;
    if ((instance.flags & FLAG_TINTED_GLOW) != 0u) { emissive *= vertex_color; }
    if (instance.emissive_texture >= 0) {
        emissive *= sample_material_texture(instance.emissive_texture, uv, uv_width).rgb;
    }
    if (instance.normal_texture >= 0 && !is_blurred()) {
        // Built around the unflipped vertex normal, then turned to face the ray,
        // which is how the raster materials treat back faces.
        let vertex_normal = n * side;
        let t = unpack4x8snorm(a.tangent) * w.x + unpack4x8snorm(b.tangent) * w.y + unpack4x8snorm(c.tangent) * w.z;
        let world_t = t.xyz * normal_matrix;
        let tangent = world_t - vertex_normal * dot(vertex_normal, world_t);
        if (dot(tangent, tangent) > 1.0e-8) {
            let tn = normalize(tangent);
            let bn = cross(vertex_normal, tn) * select(-1.0, 1.0, (t.w >= 0.0) == ((instance.flags & FLAG_FLIPPED) == 0u));
            let map = sample_material_texture(instance.normal_texture, uv, uv_width).xyz * 2.0 - 1.0;
            let mapped = normalize((tn * map.x + bn * map.y) * instance.normal_scale + vertex_normal * map.z) * side;
            if (dot(mapped, ng) > 0.0) { n = mapped; }
        }
    }

    surface.normal = n;
    surface.flags = instance.flags;
    surface.base_color = clamp(base, vec3<f32>(0.0), vec3<f32>(1.0));
    surface.metallic = clamp(metallic, 0.0, 1.0);
    let r = clamp(roughness, 0.04, 1.0);
    surface.alpha = r * r;
    // One-sided surfaces only emit from the side the raster renderer draws.
    let emits = surface.front_face || (instance.flags & FLAG_DOUBLE_SIDED) != 0u;
    surface.emissive = select(vec3<f32>(0.0), emissive, emits);
    surface.ior = instance.ior;
    surface.light_pdf = instance.light_pdf;
    return surface;
}

// ---- BSDF ----------------------------------------------------------------

fn fresnel_schlick(cosine: f32, f0: vec3<f32>) -> vec3<f32> {
    let m = clamp(1.0 - cosine, 0.0, 1.0);
    let m2 = m * m;
    return f0 + (vec3<f32>(1.0) - f0) * (m2 * m2 * m);
}

fn ggx_d(noh: f32, a2: f32) -> f32 {
    let d = noh * noh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn ggx_g1(nox: f32, a2: f32) -> f32 {
    return 2.0 * nox / (nox + sqrt(a2 + (1.0 - a2) * nox * nox));
}

fn ggx_g2(nov: f32, nol: f32, a2: f32) -> f32 {
    let gv = nol * sqrt(a2 + (1.0 - a2) * nov * nov);
    let gl = nov * sqrt(a2 + (1.0 - a2) * nol * nol);
    return 2.0 * nov * nol / max(gv + gl, 1.0e-12);
}

// Visible-normal sampling by spherical caps (Dupuy and Benyoub 2023). `v` is in
// the local frame.
fn sample_ggx_half(v: vec3<f32>, alpha: f32, u: vec2<f32>) -> vec3<f32> {
    let vh = normalize(vec3<f32>(v.xy * alpha, v.z));
    let phi = 2.0 * PI * u.x;
    let z = (1.0 - u.y) * (1.0 + vh.z) - vh.z;
    let s = sqrt(clamp(1.0 - z * z, 0.0, 1.0));
    let h = vec3<f32>(s * cos(phi), s * sin(phi), z) + vh;
    return normalize(vec3<f32>(h.xy * alpha, max(h.z, 1.0e-6)));
}

fn specular_f0(surface: Surface) -> vec3<f32> {
    return mix(vec3<f32>(0.04), surface.base_color, surface.metallic);
}

fn specular_probability(surface: Surface, nov: f32) -> f32 {
    let specular = luminance(fresnel_schlick(nov, specular_f0(surface)));
    let diffuse = luminance(surface.base_color) * (1.0 - surface.metallic);
    return clamp(specular / max(specular + diffuse, 1.0e-4), 0.1, select(1.0, 0.9, diffuse > 0.0));
}

struct BsdfEval {
    // BSDF times cosine.
    value: vec3<f32>,
    // The part of `value` from the diffuse lobe.
    diffuse: vec3<f32>,
    pdf: f32,
};

fn evaluate_bsdf(surface: Surface, v: vec3<f32>, l: vec3<f32>) -> BsdfEval {
    var result: BsdfEval;
    let nol = dot(surface.normal, l);
    let nov = max(dot(surface.normal, v), 1.0e-4);
    if (nol <= 0.0 || dot(surface.geometric_normal, l) <= 0.0) { return result; }
    let h = normalize(v + l);
    let noh = clamp(dot(surface.normal, h), 0.0, 1.0);
    let voh = clamp(dot(v, h), 0.0, 1.0);
    let a2 = surface.alpha * surface.alpha;
    let f = fresnel_schlick(voh, specular_f0(surface));
    let d = ggx_d(noh, a2);
    let specular = f * (d * ggx_g2(nov, nol, a2) / (4.0 * nov * nol));
    let diffuse = (vec3<f32>(1.0) - f) * (1.0 - surface.metallic) * surface.base_color / PI;
    let p = specular_probability(surface, nov);
    result.value = (diffuse + specular) * nol;
    result.diffuse = diffuse * nol;
    result.pdf = p * d * ggx_g1(nov, a2) / (4.0 * nov) + (1.0 - p) * nol / PI;
    return result;
}

fn sample_bsdf(surface: Surface, v: vec3<f32>) -> vec3<f32> {
    let frame = basis(surface.normal);
    let nov = max(dot(surface.normal, v), 1.0e-4);
    let u = random2();
    if (random() < specular_probability(surface, nov)) {
        let h = frame * sample_ggx_half(v * frame, surface.alpha, u);
        return reflect(-v, h);
    }
    let disk = sample_disk(u);
    return frame * vec3<f32>(disk, sqrt(max(1.0 - dot(disk, disk), 0.0)));
}

fn fresnel_dielectric(cos_i: f32, eta: f32) -> f32 {
    let sin2_t = eta * eta * (1.0 - cos_i * cos_i);
    if (sin2_t >= 1.0) { return 1.0; }
    let cos_t = sqrt(1.0 - sin2_t);
    let parallel = (cos_i - eta * cos_t) / (cos_i + eta * cos_t);
    let perpendicular = (eta * cos_i - cos_t) / (eta * cos_i + cos_t);
    return 0.5 * (parallel * parallel + perpendicular * perpendicular);
}

// Bits of the G-buffer's object ID.
const ID_GLASS: u32 = 0x80000000u;
// The guides describe what is seen in or through the first surface.
const ID_THROUGH: u32 = 0x40000000u;

// Which half of a glass surface's light to follow.
const SPLIT_NONE: u32 = 0u;
const SPLIT_REFLECT: u32 = 1u;
const SPLIT_TRANSMIT: u32 = 2u;

struct GlassSample {
    direction: vec3<f32>,
    weight: vec3<f32>,
    transmitted: bool,
};

fn sample_glass(surface: Surface, v: vec3<f32>, split: u32) -> GlassSample {
    var result: GlassSample;
    var h = surface.normal;
    let frame = basis(surface.normal);
    let local_v = v * frame;
    if (surface.alpha > 0.0017 && local_v.z > 1.0e-4) {
        h = frame * sample_ggx_half(local_v, surface.alpha, random2());
    }
    let cos_i = clamp(dot(v, h), 1.0e-4, 1.0);
    let thin = (surface.flags & FLAG_THIN) != 0u;
    let eta = select(surface.ior, 1.0 / surface.ior, surface.front_face || thin);
    var f = fresnel_dielectric(cos_i, eta);
    // Light bouncing between the two faces of a pane.
    if (thin) { f = 2.0 * f / (1.0 + f); }
    var reflected = split == SPLIT_REFLECT;
    // Following both halves, each carries its share instead of being picked by it.
    var share = select(f, 1.0 - f, split == SPLIT_TRANSMIT);
    if (split == SPLIT_NONE) {
        reflected = random() < f;
        share = 1.0;
    }
    if (reflected) {
        result.direction = reflect(-v, h);
        result.weight = vec3<f32>(share);
        // A rough facet can point the reflection into the glass.
        if (dot(result.direction, surface.geometric_normal) <= 0.0) { result.weight = vec3<f32>(0.0); }
        return result;
    }
    result.transmitted = true;
    if (thin) {
        result.direction = -v;
        result.weight = surface.base_color * share;
        return result;
    }
    result.direction = refract(-v, h, eta);
    result.weight = sqrt(surface.base_color) * share;
    if (dot(result.direction, surface.geometric_normal) >= 0.0) { result.weight = vec3<f32>(0.0); }
    return result;
}

// ---- Direct lighting -----------------------------------------------------

struct LightSample {
    direction: vec3<f32>,
    distance: f32,
    radiance: vec3<f32>,
    casts_shadows: bool,
};

fn sample_light(light: Light, position: vec3<f32>, u: vec2<f32>) -> LightSample {
    var result: LightSample;
    result.casts_shadows = light.casts_shadows != 0u;
    let disk = sample_disk(u);
    if (light.kind == LIGHT_DIRECTIONAL) {
        let frame = basis(-light.direction);
        result.direction = normalize(frame * vec3<f32>(disk * globals.sun_radius, 1.0));
        result.distance = T_MAX;
        result.radiance = light.radiance;
        return result;
    }
    let to_center = light.position - position;
    let distance2 = max(dot(to_center, to_center), 0.0001);
    let distance = sqrt(distance2);
    let axis = to_center / distance;
    var attenuation = range_attenuation(distance, light.range) / distance2;
    if (light.kind == LIGHT_SPOT) {
        let cone = clamp((dot(-axis, light.direction) - light.cos_outer) / max(light.cos_inner - light.cos_outer, 0.001), 0.0, 1.0);
        attenuation *= cone * cone;
    }
    result.radiance = light.radiance * attenuation;
    // Aim at a small disk for soft shadows; brightness stays that of the point.
    let radius = min(globals.light_radius, distance * 0.5);
    let target_point = light.position + basis(axis) * vec3<f32>(disk * radius, 0.0);
    let to_target = target_point - position;
    result.distance = length(to_target);
    result.direction = to_target / result.distance;
    return result;
}

// Light that reaches a surface if nothing is in between.
struct Direct {
    value: vec3<f32>,
    diffuse: vec3<f32>,
    direction: vec3<f32>,
    // 0 if nothing can be.
    distance: f32,
    // Whether the light moved since the previous frame.
    moved: bool,
};

fn add_shadow(light: Direct, surface: Surface) -> Direct {
    if (light.distance <= 0.0) { return light; }
    let origin = offset_origin(surface.shadow_position, surface.geometric_normal);
    let visible = visibility(origin, light.direction, light.distance);
    if (light.moved && max_component(visible) <= 0.0) { met_moving_shadow = true; }
    return Direct(light.value * visible, light.diffuse * visible, light.direction, light.distance, light.moved);
}

// Resample up to 16 lights by unshadowed contribution. Every light is
// considered when the scene has 16 or fewer.
fn direct_analytic(surface: Surface, v: vec3<f32>) -> Direct {
    let count = globals.light_count;
    if (count == 0u) { return Direct(); }
    let candidates = min(count, 16u);
    let subset_scale = f32(count) / f32(candidates);
    var total = 0.0;
    var chosen_value = vec3<f32>(0.0);
    var chosen_diffuse = vec3<f32>(0.0);
    var chosen_weight = 0.0;
    var chosen: LightSample;
    var chosen_index = 0u;
    for (var i = 0u; i < candidates; i++) {
        var index = i;
        if (count > candidates) { index = min(u32(random() * f32(count)), count - 1u); }
        let light = sample_light(lights[index], surface.position, random2());
        let bsdf = evaluate_bsdf(surface, v, light.direction);
        let value = bsdf.value * light.radiance;
        let weight = luminance(value);
        if (weight <= 0.0) { continue; }
        total += weight;
        if (random() * total < weight) {
            chosen_value = value;
            chosen_diffuse = bsdf.diffuse * light.radiance;
            chosen_weight = weight;
            chosen = light;
            chosen_index = index;
        }
    }
    if (chosen_weight <= 0.0) { return Direct(); }
    let scale = total / chosen_weight * subset_scale;
    return Direct(chosen_value * scale, chosen_diffuse * scale, chosen.direction,
        select(0.0, chosen.distance * 0.9999, chosen.casts_shadows),
        chosen_index < 32u && ((globals.moved_lights >> chosen_index) & 1u) != 0u);
}

// One triangle of a glowing object, picked in proportion to its size.
fn pick_triangle(emitter: Emitter) -> EmissiveTriangle {
    let pick = random();
    var low = emitter.first_share;
    var high = low + emitter.triangles - 1u;
    while (low < high) {
        let middle = (low + high) / 2u;
        if (emitter_shares[middle] <= pick) { low = middle + 1u; } else { high = middle; }
    }
    let primitive = low - emitter.first_share;
    let tri = triangle_indices(instances[emitter.instance], primitive);
    let v0 = vec4<f32>(vertex_position(vertices[tri.x]), 1.0) * emitter.object_to_world;
    let v1 = vec4<f32>(vertex_position(vertices[tri.y]), 1.0) * emitter.object_to_world;
    let v2 = vec4<f32>(vertex_position(vertices[tri.z]), 1.0) * emitter.object_to_world;
    return EmissiveTriangle(v0, emitter.instance, v1 - v0, primitive, v2 - v0);
}

// One triangle of all that glow, picked in proportion to the light that it sends.
fn pick_glowing() -> EmissiveTriangle {
    let pick = random();
    var low = 0u;
    var high = globals.emitter_count - 1u;
    while (low < high) {
        let middle = (low + high) / 2u;
        if (emitters[middle].cdf <= pick) { low = middle + 1u; } else { high = middle; }
    }
    return pick_triangle(emitters[low]);
}

// Light that an emissive triangle sends from the point `e1 * u.x + e2 * u.y`.
fn emission_at(light: EmissiveTriangle, u: vec2<f32>) -> vec3<f32> {
    let instance = instances[light.instance];
    var emitted = instance.emissive;
    let tri = triangle_indices(instance, light.primitive);
    if ((instance.flags & FLAG_TINTED_GLOW) != 0u) {
        // One color per sprite.
        emitted *= unpack4x8unorm(vertices[tri.x].color).rgb;
    }
    if (instance.emissive_texture >= 0) {
        let uv = vertices[tri.x].uv * (1.0 - u.x - u.y) + vertices[tri.y].uv * u.x + vertices[tri.z].uv * u.y;
        let level = level_of_size(instance.emissive_texture, 64.0);
        emitted *= textureSampleLevel(material_textures[instance.emissive_texture], material_sampler, uv * instance.uv_scale, level).rgb;
    }
    // A path that heads for the light passes through where it is see-through.
    if ((instance.flags & (FLAG_ALPHA_MASK | FLAG_ALPHA_BLEND)) != 0u) {
        emitted *= candidate_opacity(instance, light.primitive, u);
    }
    return emitted;
}

// A place on something that glows.
struct Glow {
    position: vec3<f32>,
    // How likely it is picked, for each square meter.
    pdf: f32,
    emitted: vec3<f32>,
    instance: u32,
    normal: vec3<f32>,
    // `FLAG_BILLBOARD` and `FLAG_DOUBLE_SIDED` of its instance.
    flags: u32,
};

// Together `GLOWS` in `path_tracer.rs`.
const GLOW_GROUPS: u32 = 64u;
const GLOWS_IN_GROUP: u32 = 256u;

// What the first steps of a frame find out for the others.
struct Prepared {
    // Places to aim shadow rays at, in groups. To find one takes many steps through tables that
    // are spread all over the memory, so paths only pick one of these, and those of a workgroup
    // from the same group.
    glows: array<Glow, GLOW_GROUPS * GLOWS_IN_GROUP>,
    // See `find_fog_walls`.
    fog_walls: array<array<f32, 6>>,
};

@group(0) @binding(20) var<storage, read_write> prepared: Prepared;

@compute @workgroup_size(64)
fn find_glows(@builtin(global_invocation_id) id: vec3<u32>) {
    seed_rng(vec2<u32>(id.x, 0xffffffffu), globals.sample_index);
    let light = pick_glowing();
    let instance = instances[light.instance];
    var u = random2();
    if (u.x + u.y > 1.0) { u = vec2<f32>(1.0) - u; }
    prepared.glows[id.x] = Glow(
        light.v0 + light.e1 * u.x + light.e2 * u.y,
        instance.light_pdf,
        emission_at(light, u),
        light.instance,
        front_normal(instance, light.e1, light.e2),
        instance.flags & (FLAG_BILLBOARD | FLAG_DOUBLE_SIDED),
    );
}

fn pick_glow() -> Glow {
    return prepared.glows[u32(together.y * f32(GLOW_GROUPS)) * GLOWS_IN_GROUP + u32(random() * f32(GLOWS_IN_GROUP))];
}

fn direct_emissive(surface: Surface, v: vec3<f32>) -> Direct {
    if (globals.emitter_count == 0u) { return Direct(); }
    let glow = pick_glow();
    note_mover(glow.instance);
    let moved = DENOISING && motion[glow.instance].moved != 0u;
    let to_light = glow.position - offset_origin(surface.shadow_position, surface.geometric_normal);
    let distance2 = dot(to_light, to_light);
    let distance = sqrt(distance2);
    if (distance < 1.0e-5) { return Direct(); }
    let l = to_light / distance;
    var cos_light = dot(glow.normal, -l);
    if ((glow.flags & FLAG_BILLBOARD) != 0u) { cos_light = 1.0; }
    if (cos_light <= 0.0 && (glow.flags & FLAG_DOUBLE_SIDED) == 0u) { return Direct(); }
    let bsdf = evaluate_bsdf(surface, v, l);
    if (max_component(bsdf.value) <= 0.0) { return Direct(); }

    let pdf = glow.pdf * distance2 / max(abs(cos_light), 1.0e-6);
    let weight = power_heuristic(pdf, bsdf.pdf) / pdf;
    return Direct(bsdf.value * glow.emitted * weight, bsdf.diffuse * glow.emitted * weight, l, distance * 0.9995, moved);
}

// Lamps and glowing surfaces. Both get a shadow ray where the camera sees the result.
// Further along, if there is light from both, only one does, picked by how bright it would
// be without shadows. Photons have `brought` this share of what lamps send off a mirror
// already.
fn direct_light(surface: Surface, v: vec3<f32>, first: bool, brought: f32) -> Direct {
    var a = direct_analytic(surface, v);
    var b = direct_emissive(surface, v);
    if (!first) {
        if (a.distance > 0.0) { a.value = mix(a.value, a.diffuse, brought); }
        let weights = vec2<f32>(luminance(a.value), luminance(b.value));
        if (all(weights > vec2<f32>(0.0))) {
            let share = weights.y / (weights.x + weights.y);
            if (random() < share) {
                a = Direct();
                b.value /= share;
                b.diffuse /= share;
            } else {
                b = Direct();
                a.value /= 1.0 - share;
                a.diffuse /= 1.0 - share;
            }
        }
    }
    // A loop, so that the shader has the code for shadow rays only once here: written out
    // for each, scenes take up to a quarter longer.
    var sum = Direct();
    var light = a;
    if (max_component(a.value) <= 0.0) {
        light = b;
        b = Direct();
    }
    loop {
        light = add_shadow(light, surface);
        sum.value += light.value;
        sum.diffuse += light.diffuse;
        if (b.distance <= 0.0) { break; }
        light = b;
        b = Direct();
    }
    return sum;
}

// ---- Integrator ----------------------------------------------------------

fn clamp_radiance(value: vec3<f32>, bounce: u32) -> vec3<f32> {
    if (globals.clamp_indirect <= 0.0 || bounce == 0u) { return value; }
    let peak = max_component(value);
    return value * min(1.0, globals.clamp_indirect / max(peak, 1.0e-6));
}

struct Ray {
    origin: vec3<f32>,
    direction: vec3<f32>,
};

fn camera_ray(pixel: vec2<f32>) -> Ray {
    let ndc = pixel / vec2<f32>(globals.size) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let far = globals.inverse_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    var ray: Ray;
    ray.origin = globals.camera_position.xyz;
    ray.direction = normalize(far.xyz / far.w - ray.origin);
    return ray;
}

// The ray that sees the same point in focus from somewhere else on the lens. Only for
// reference mode: the other modes' guides show a sharp picture.
fn through_lens(ray: Ray) -> Ray {
    if (SPLIT_SIGNALS || globals.lens_right.w <= 0.0) { return ray; }
    let depth = (globals.view_proj * vec4<f32>(ray.direction, 0.0)).w;
    let focus = ray.origin + ray.direction * (globals.lens_right.w / depth);
    let place = sample_disk(random2());
    var bent: Ray;
    bent.origin = ray.origin + globals.lens_right.xyz * place.x + globals.lens_up.xyz * place.y;
    bent.direction = normalize(focus - bent.origin);
    return bent;
}

// The raster renderer culls back faces of one-sided materials, so camera rays
// look through them too.
fn trace_camera(ray: Ray) -> Hit {
    var origin = ray.origin;
    var travelled = 0.0;
    for (var i = 0u; i < 8u; i++) {
        var hit = trace(origin, ray.direction, MASK_CAMERA);
        if (hit.kind == KIND_NONE) { return hit; }
        let instance = instances[hit.instance];
        travelled += hit.t;
        hit.t = travelled;
        if ((instance.flags & (FLAG_DOUBLE_SIDED | FLAG_GLASS)) != 0u) { return hit; }
        let tri = triangle_indices(instance, hit.primitive);
        let p0 = hit.object_to_world * vec4<f32>(vertex_position(vertices[tri.x]), 1.0);
        let p1 = hit.object_to_world * vec4<f32>(vertex_position(vertices[tri.y]), 1.0);
        let p2 = hit.object_to_world * vec4<f32>(vertex_position(vertices[tri.z]), 1.0);
        let ng = front_normal(instance, p1 - p0, p2 - p0);
        if (dot(ng, ray.direction) < 0.0) { return hit; }
        origin = offset_origin(ray.origin + ray.direction * travelled, ng);
    }
    var none: Hit;
    return none;
}

// What the G-buffer's ray hit, for paths that start with the same ray. Only when DENOISING:
// asking for that where it is read lets the other modes leave it out, which is far quicker.
var<private> seen_known: bool;
var<private> seen_hit: Hit;
var<private> seen_surface: Surface;
// Whether the G-buffer describes something half transparent, rather than what is behind.
var<private> guided_by_layer: bool;

struct PathSample {
    // Diffuse light from the first surface, divided by its albedo.
    diffuse: vec3<f32>,
    albedo: vec3<f32>,
    // Light seen directly: emitters and sky.
    emission: vec3<f32>,
    radiance: vec3<f32>,
    // Distance travelled from the first surface.
    specular_distance: f32,
    // 1 if the first surface, its shadows, or what it reflects moved.
    mover: f32,
    // Whether what the camera sees, if need be in a mirror or through glass, is in a
    // moving shadow.
    moving_shadow: bool,
    // Length of the path to what the camera sees, if need be in a mirror or through glass.
    // Sky is where the fog's cells end.
    seen_distance: f32,
    did_split: bool,
};

// `split` only matters when the first surface is glass. Radiance comes back
// without fog, so that two halves can be added before it is applied.
fn path_radiance(primary: Ray, split: u32) -> PathSample {
    var did_split = false;
    var branch_weight = 1.0;
    var ray = primary;
    var radiance = vec3<f32>(0.0);
    var throughput = vec3<f32>(1.0);
    var bsdf_pdf = 0.0;
    // Whether light sampling could reach what the path does: it looks from the last
    // surface that scattered light straight through glass, but not at what that mirrors.
    var sampled = false;
    // How far the path went since that surface.
    var since = 0.0;
    // The share of the light from there that photons bring if something focuses it, and of
    // what is found from here on.
    var collected = 0.0;
    var brought = 0.0;
    var seen_distance = 0.0;
    // Diffuse light from the first surface, and the share of anything found
    // further along the path that left it through the diffuse lobe.
    var diffuse = vec3<f32>(0.0);
    var diffuse_share = vec3<f32>(0.0);
    var albedo = vec3<f32>(0.0);
    var emission = vec3<f32>(0.0);
    var specular_distance = 0.0;
    var mover = 0.0;
    var moving_shadow = false;
    var seen_directly = true;
    // A cell that this path tells about the light on it, which part of what is found
    // from there on falls on it, and the sum of that.
    var teaching = false;
    var taught_place = vec4<u32>(0u);
    var taught_share = vec3<f32>(0.0);
    var taught = vec3<f32>(0.0);
    met_mover = false;
    cone_width = 0.0;
    cone_angle = globals.pixel_angle;

    for (var bounce = 0u; bounce <= globals.max_bounces; bounce++) {
        var hit: Hit;
        if (bounce > 0u) {
            hit = trace(ray.origin, ray.direction, MASK_ALL);
        } else if (DENOISING && seen_known) {
            hit = seen_hit;
        } else {
            hit = trace_camera(ray);
        }
        if (DENOISING && bounce == 1u && hit.kind != KIND_NONE && motion[hit.instance].moved != 0u) { mover = 1.0; }
        if (SPLIT_SIGNALS && bounce == 1u) { specular_distance = select(hit.t, 1.0e4, hit.kind == KIND_NONE); }
        // What the camera sees is as bright as it is, also in a mirror or through glass. But
        // not the sun there: a glint of it is so small and bright that it would flicker.
        let depth = select(bounce, 0u, seen_directly);
        if (hit.kind == KIND_NONE) {
            var seen = sky_radiance(ray.direction, bounce == 0u);
            if (!sampled) { seen += sun_disc(ray.direction) * (1.0 - brought); }
            let sky = clamp_radiance(throughput * seen, bounce);
            if (seen_directly) { seen_distance = max(seen_distance, FOG_REACH / dot(primary.direction, fog.forward.xyz)); }
            radiance += sky;
            taught += taught_share * seen;
            if (SPLIT_SIGNALS) {
                diffuse += sky * diffuse_share;
                if (bounce == 0u) { emission += sky; }
            }
            break;
        }
        since += hit.t;
        if (seen_directly) { seen_distance += hit.t; }
        if (bounce <= 1u) { note_mover(hit.instance); }

        cone_width += cone_angle * hit.t;
        var surface: Surface;
        if (DENOISING && bounce == 0u && seen_known) { surface = seen_surface; } else { surface = load_surface(hit, ray.direction, cone_width); }
        let v = -ray.direction;

        if (max_component(surface.emissive) > 0.0) {
            var weight = 1.0;
            if (surface.light_pdf > 0.0) {
                if (sampled) {
                    var cosine = max(abs(dot(surface.geometric_normal, v)), 1.0e-6);
                    if ((surface.flags & FLAG_BILLBOARD) != 0u) { cosine = 1.0; }
                    weight = power_heuristic(bsdf_pdf, surface.light_pdf * since * since / cosine);
                }
                weight *= 1.0 - brought;
            }
            let emitted = clamp_radiance(throughput * surface.emissive * weight, depth);
            radiance += emitted;
            taught += taught_share * surface.emissive * weight;
            if (SPLIT_SIGNALS) {
                diffuse += emitted * diffuse_share;
                if (bounce == 0u) { emission += emitted; }
            }
        }
        if (LIGHT_CACHE && bounce > 0u && scatters_evenly(surface)) {
            let level = light_level(surface.position);
            // Not where one could make out the cells.
            if (4.0 * cone_width > exp2(level)) {
                let place = taught_places(surface, level);
                var known = known_light(surface, level, place.xy);
                if (known.w < ENOUGH_SAMPLES && 4.0 * cone_width > exp2(level + WIDER)) {
                    known = known_light(surface, level + WIDER, place.zw);
                    // The cell itself still wants some.
                    known.w = min(known.w, PLENTY_OF_SAMPLES);
                }
                let reflectance = matte_reflectance(surface);
                if (known.w >= ENOUGH_SAMPLES) {
                    let found = clamp_radiance(throughput * reflectance * known.rgb, bounce);
                    radiance += found;
                    if (SPLIT_SIGNALS) { diffuse += found * diffuse_share; }
                    taught += taught_share * reflectance * known.rgb;
                    if (teaching || !cell_wants_more(known.w)) { break; }
                    throughput = vec3<f32>(0.0);
                }
                if (!teaching && bounce < globals.max_bounces) {
                    teaching = true;
                    taught_place = place;
                    taught_share = vec3<f32>(1.0);
                    throughput *= reflectance;
                    surface.base_color = vec3<f32>(1.0);
                    surface.metallic = 0.0;
                    surface.alpha = 1.0;
                }
            }
        }
        if (bounce == globals.max_bounces) { break; }

        let focuses = CAUSTICS && (surface.flags & FLAG_CAUSTIC) != 0u;
        if ((surface.flags & FLAG_GLASS) != 0u) {
            var half = SPLIT_NONE;
            if (bounce == 0u && split != SPLIT_NONE) {
                half = split;
                did_split = true;
            }
            let glass = sample_glass(surface, v, half);
            if (half != SPLIT_NONE) { branch_weight = max(max_component(glass.weight), 1.0e-3); }
            throughput *= glass.weight;
            taught_share *= glass.weight;
            sampled = sampled && glass.transmitted && !focuses;
            if (focuses) { brought = collected; }
            // Not what few of the paths find.
            seen_directly = seen_directly && is_glass(surface) && (glass.transmitted || half != SPLIT_NONE);
            let side = select(1.0, -1.0, glass.transmitted);
            ray.origin = offset_origin(surface.position, surface.geometric_normal * side);
            ray.direction = glass.direction;
        } else {
            met_moving_shadow = false;
            let light = direct_light(surface, v, bounce == 0u, select(0.0, collected, focuses));
            if (seen_directly) { moving_shadow = met_moving_shadow; }
            let direct = clamp_radiance(throughput * light.value, depth);
            radiance += direct;
            taught += taught_share * light.value;
            if (SPLIT_SIGNALS && bounce == 0u) {
                albedo = surface.base_color * (1.0 - surface.metallic);
                diffuse += throughput * light.diffuse;
                // Rays further along the path would flag far too much.
                mover = select(0.0, 1.0, met_mover);
            } else if (SPLIT_SIGNALS) {
                diffuse += direct * diffuse_share;
            }
            if (CAUSTICS && surface.metallic < 1.0) {
                let shade = surface.base_color * (1.0 - surface.metallic) * 0.96 / PI;
                let caustics = shade * caustic_light(surface, seen_directly);
                let focused = clamp_radiance(throughput * caustics, depth);
                radiance += focused;
                taught += taught_share * caustics;
                if (SPLIT_SIGNALS) { diffuse += focused * select(diffuse_share, vec3<f32>(1.0), bounce == 0u); }
            }

            let l = sample_bsdf(surface, v);
            let bsdf = evaluate_bsdf(surface, v, l);
            if (bsdf.pdf <= 0.0) { break; }
            throughput *= bsdf.value / bsdf.pdf;
            taught_share *= bsdf.value / bsdf.pdf;
            if (SPLIT_SIGNALS && bounce == 0u) { diffuse_share = bsdf.diffuse / max(bsdf.value, vec3<f32>(1.0e-20)); }
            bsdf_pdf = bsdf.pdf;
            sampled = true;
            since = 0.0;
            // Photons end where light is scattered evenly, and go on where it is mirrored.
            let evenly = luminance(bsdf.diffuse) / max(luminance(bsdf.value), 1.0e-20);
            collected = select(evenly, collected * (1.0 - evenly), focuses);
            brought = 0.0;
            seen_directly = seen_directly && is_mirror(surface);
            ray.origin = offset_origin(surface.position, surface.geometric_normal);
            ray.direction = l;
        }

        cone_angle += surface.alpha * ROUGH_CONE;

        // Russian roulette.
        if (bounce >= 2u) {
            // Judged without the split's share, or the weak half would nearly
            // always be cut off and then return as a sparkle.
            let survive = clamp(max(max_component(throughput) / branch_weight, max_component(taught_share)), 0.05, 0.95);
            if (random() >= survive) { break; }
            throughput /= survive;
            taught_share /= survive;
        }
        if (max(max_component(throughput), max_component(taught_share)) <= 0.0) { break; }
    }
    if (LIGHT_CACHE && teaching) { teach(taught_place, clamp_radiance(taught, 1u)); }

    let demodulated = diffuse / max(albedo, vec3<f32>(1.0e-3));
    return PathSample(demodulated, albedo, emission, radiance, specular_distance, mover, moving_shadow, seen_distance, did_split);
}

// ---- G-buffer ------------------------------------------------------------

fn pixel_of(clip: vec4<f32>) -> vec2<f32> {
    let ndc = clip.xy / clip.w;
    return (ndc * vec2<f32>(0.5, -0.5) + 0.5) * vec2<f32>(globals.size);
}

// Where something now at `current` was last frame, relative to it, in pixels.
fn screen_motion(current: vec4<f32>, previous: vec4<f32>) -> vec2<f32> {
    // Behind the previous camera: point far off screen.
    if (previous.w <= 0.0 || current.w <= 0.0) { return vec2<f32>(1.0e6); }
    return pixel_of(previous) - pixel_of(current);
}

fn depth_of(position: vec3<f32>) -> f32 {
    let clip = globals.view_proj * vec4<f32>(position, 1.0);
    return clamp(clip.z / clip.w, 0.0, 1.0);
}

// Where a ray meets the triangle that another one hit, or -1.
fn distance_to_triangle(ray: Ray, hit: Hit) -> f32 {
    let tri = triangle_indices(instances[hit.instance], hit.primitive);
    let p0 = hit.object_to_world * vec4<f32>(vertex_position(vertices[tri.x]), 1.0);
    let e1 = hit.object_to_world * vec4<f32>(vertex_position(vertices[tri.y]), 1.0) - p0;
    let e2 = hit.object_to_world * vec4<f32>(vertex_position(vertices[tri.z]), 1.0) - p0;
    let p = cross(ray.direction, e2);
    let scale = 1.0 / dot(e1, p);
    let s = ray.origin - p0;
    let q = cross(s, e1);
    let u = scale * dot(s, p);
    let v = scale * dot(ray.direction, q);
    // Also false for what isn't a number, when it is seen edge-on.
    return select(-1.0, scale * dot(e2, q), u >= 0.0 && v >= 0.0 && u + v <= 1.0);
}

// `near` is the hit of a ray through another point of the pixel. Usually this one meets
// the same triangle.
fn centre_depth(pixel: vec2<u32>, near: Hit) -> f32 {
    seed_rng(pixel, 0xfffffffeu);
    let ray = camera_ray(vec2<f32>(pixel) + 0.5);
    if (near.kind != KIND_NONE) {
        let t = distance_to_triangle(ray, near);
        if (t > 0.0) { return depth_of(ray.origin + ray.direction * t); }
    }
    deterministic_alpha = true;
    let hit = trace_camera(ray);
    deterministic_alpha = false;
    if (hit.kind == KIND_NONE) { return 1.0; }
    return depth_of(ray.origin + ray.direction * hit.t);
}

fn hit_position(hit: Hit) -> vec3<f32> {
    let tri = triangle_indices(instances[hit.instance], hit.primitive);
    let w = vec3<f32>(1.0 - hit.barycentrics.x - hit.barycentrics.y, hit.barycentrics.x, hit.barycentrics.y);
    let local = vertex_position(vertices[tri.x]) * w.x + vertex_position(vertices[tri.y]) * w.y + vertex_position(vertices[tri.z]) * w.z;
    return hit.object_to_world * vec4<f32>(local, 1.0);
}

// Where the point a ray hit was on the previous frame.
fn position_before(hit: Hit) -> vec3<f32> {
    let instance = instances[hit.instance];
    let previous = motion[hit.instance];
    let tri = triangle_indices(instance, hit.primitive) + vec3<u32>(previous.previous_first_vertex - instance.first_vertex);
    let w = vec3<f32>(1.0 - hit.barycentrics.x - hit.barycentrics.y, hit.barycentrics.x, hit.barycentrics.y);
    let local_before = vertex_position(vertices[tri.x]) * w.x + vertex_position(vertices[tri.y]) * w.y
        + vertex_position(vertices[tri.z]) * w.z;
    return vec4<f32>(local_before, 1.0) * previous.previous_object_to_world;
}

fn vertex_normal(tri: vec3<u32>, w: vec3<f32>) -> vec3<f32> {
    return octahedral_decode(vertices[tri.x].normal) * w.x + octahedral_decode(vertices[tri.y].normal) * w.y
        + octahedral_decode(vertices[tri.z].normal) * w.z;
}

fn is_glass(surface: Surface) -> bool { return (surface.flags & FLAG_GLASS) != 0u && surface.alpha < 0.01; }

fn is_mirror(surface: Surface) -> bool {
    return (surface.flags & FLAG_GLASS) == 0u && surface.metallic > 0.9 && surface.alpha < 0.0025;
}

// Metal that shows nothing but a reflection, sharp enough to follow. DLSS hardly minds the
// motion of reflections, and would leave a trail of those that move over a still surface.
fn is_guided_by_reflection(surface: Surface) -> bool {
    return globals.fixed_jitter == 2u && surface.metallic > 0.9 && surface.alpha < 0.04;
}

// ---- Motion in mirrors and through glass ---------------------------------

// A sharp path from the camera, and what it leads to.
struct Path {
    hit: Hit,
    surface: Surface,
    // Of the last ray.
    direction: vec3<f32>,
    // Length of the whole path, and how much longer it was in the previous frame, up to
    // where the last ray starts.
    distance: f32,
    longer: f32,
    // How the place where the last ray starts and its direction would differ, to first
    // order. Columns: in the previous frame, for the same direction at the camera; and
    // for that direction turned a little to one side, and to the other.
    places: mat3x3<f32>,
    directions: mat3x3<f32>,
}

fn camera_path(ray: Ray, hit: Hit, surface: Surface) -> Path {
    let sides = basis(ray.direction);
    let moved = globals.previous_camera - globals.camera_position.xyz;
    let still = vec3<f32>(0.0);
    return Path(hit, surface, ray.direction, hit.t, 0.0, mat3x3<f32>(moved, still, still), mat3x3<f32>(still, sides[0], sides[1]));
}

// Follows a path off or into the surface it leads to, in the direction
// `next = keep * direction + push * normal`. Ray differentials (Igehy 1999), with the
// surface's own movement as one more thing that differs. Leaves out the new surface.
fn follow(path: Path, next: vec3<f32>, keep: f32) -> Path {
    let hit = path.hit;
    let surface = path.surface;
    let d = path.direction;
    let n = surface.normal;
    let tri = triangle_indices(instances[hit.instance], hit.primitive);
    let w = vec3<f32>(1.0 - hit.barycentrics.x - hit.barycentrics.y, hit.barycentrics.x, hit.barycentrics.y);
    let side = select(-1.0, 1.0, surface.front_face);
    let normal_matrix = mat3x3<f32>(hit.world_to_object[0], hit.world_to_object[1], hit.world_to_object[2]) * side;

    // How the normal turns along the surface: by `bend_1` for each step along `e1`.
    let e1 = hit.object_to_world * vec4<f32>(vertex_position(vertices[tri.y]) - vertex_position(vertices[tri.x]), 0.0);
    let e2 = hit.object_to_world * vec4<f32>(vertex_position(vertices[tri.z]) - vertex_position(vertices[tri.x]), 0.0);
    let across = cross(e1, e2);
    let area = max(dot(across, across), 1.0e-30);
    let step_1 = cross(e2, across) / area;
    let step_2 = cross(across, e1) / area;
    let n0 = normalize(octahedral_decode(vertices[tri.x].normal) * normal_matrix);
    let bend_1 = normalize(octahedral_decode(vertices[tri.y].normal) * normal_matrix) - n0;
    let bend_2 = normalize(octahedral_decode(vertices[tri.z].normal) * normal_matrix) - n0;

    var shift = vec3<f32>(0.0);
    var turn = vec3<f32>(0.0);
    let previous = motion[hit.instance];
    if (previous.moved != 0u) {
        shift = position_before(hit) - surface.position;
        let m = previous.previous_object_to_world;
        let local = vertex_normal(tri + vec3<u32>(previous.previous_first_vertex - instances[hit.instance].first_vertex), w);
        let smooth_normal = normalize(vertex_normal(tri, w) * normal_matrix);
        let before = normalize(vec3<f32>(
            dot(cross(m[1].xyz, m[2].xyz), local),
            dot(cross(m[2].xyz, m[0].xyz), local),
            dot(cross(m[0].xyz, m[1].xyz), local)));
        turn = before * sign(dot(before, smooth_normal)) - smooth_normal;
    }

    var result = path;
    let push = dot(next, n) - keep * dot(d, n);
    let push_change = keep * keep * dot(d, n) / dot(next, n) - keep;
    for (var i = 0; i < 3; i++) {
        let itself = f32(i == 0);
        let way = path.directions[i];
        // From where the surface was, along the ray to where they meet.
        var place = path.places[i] + way * hit.t - shift * itself;
        let further = -dot(place, surface.geometric_normal) / dot(d, surface.geometric_normal);
        place += d * further;
        result.longer += further * itself;
        var tilt = bend_1 * dot(place, step_1) + bend_2 * dot(place, step_2);
        tilt += turn * itself - n * dot(n, tilt);
        result.places[i] = place + shift * itself;
        result.directions[i] = keep * way + push * tilt + push_change * (dot(way, n) + dot(d, tilt)) * n;
    }
    let leaves = select(-1.0, 1.0, dot(next, surface.geometric_normal) > 0.0);
    result.direction = next;
    result.hit = trace(offset_origin(surface.position, surface.geometric_normal * leaves), next, MASK_ALL);
    if (result.hit.kind == KIND_NONE) { result.hit.t = 1.0e4; }
    result.distance += result.hit.t;
    return result;
}

// What a path leads to appears straight ahead at the camera, as far away as the path is
// long. Where that was in the previous frame.
fn seen_before(path: Path, first: vec3<f32>) -> vec3<f32> {
    let along = path.direction;
    let sides = basis(along);
    let places = path.places + path.directions * path.hit.t;
    var miss = -places[0];
    if (path.hit.kind != KIND_NONE && motion[path.hit.instance].moved != 0u) {
        miss += position_before(path.hit) - hit_position(path.hit);
    }
    // The turn at the camera that makes up for it.
    let m = mat2x2<f32>(places[1] * mat2x3<f32>(sides[0], sides[1]), places[2] * mat2x3<f32>(sides[0], sides[1]));
    let wanted = miss * mat2x3<f32>(sides[0], sides[1]);
    let scale = determinant(m);
    var turn = vec2<f32>(wanted.x * m[1].y - wanted.y * m[1].x, m[0].x * wanted.y - m[0].y * wanted.x)
        / select(scale, 1.0e-20, abs(scale) < 1.0e-20);
    let distance = max(path.distance + path.longer + dot(miss, along), 0.1 * path.distance);
    turn *= path.distance / distance;
    // Where the image is bent beyond measure.
    turn *= min(1.0, 0.5 / max(length(turn), 1.0e-20));
    let start = basis(first);
    return globals.previous_camera + (first + start[0] * turn.x + start[1] * turn.y) * distance;
}

fn mirrored(path: Path) -> Path { return follow(path, reflect(path.direction, path.surface.normal), 1.0); }

// What the denoiser is guided by: the first surface, or for clear glass and
// mirrors the first other surface seen through or in them.
struct Guide {
    path: Path,
    tint: vec3<f32>,
    through: bool,
}

fn follow_guide(first: Path) -> Guide {
    var guide = Guide(first, vec3<f32>(1.0), false);
    // Only a denoised frame needs to know.
    for (var i = 0u; i < 6u && DENOISING; i++) {
        let surface = guide.path.surface;
        let d = guide.path.direction;
        if (is_glass(surface)) {
            let thin = (surface.flags & FLAG_THIN) != 0u;
            let ratio = select(select(surface.ior, 1.0 / surface.ior, surface.front_face), 1.0, thin);
            let bent = refract(d, surface.normal, ratio);
            if (dot(bent, bent) > 0.5) { guide.path = follow(guide.path, bent, ratio); } else { guide.path = mirrored(guide.path); }
            guide.tint *= select(sqrt(surface.base_color), surface.base_color, thin);
        } else if (is_mirror(surface)) {
            guide.path = mirrored(guide.path);
            guide.tint *= surface.base_color;
        } else {
            break;
        }
        guide.through = true;
        if (guide.path.hit.kind == KIND_NONE) { break; }
        guide.path.surface = load_surface(guide.path.hit, guide.path.direction, guide.path.distance * globals.pixel_angle);
    }
    return guide;
}

// The diffuse signal is divided by this.
fn decoded_albedo(packed: u32) -> vec3<f32> {
    let encoded = unpack4x8unorm(packed).rgb;
    return max(encoded * encoded, vec3<f32>(1.0e-3));
}

// Traced through the pixel centre, so that it lines up with rasterized geometry
// drawn on top and does not jitter.
fn write_gbuffer(pixel: vec2<u32>, index: u32) {
    seed_rng(pixel, 0xffffffffu);
    let center = camera_ray(vec2<f32>(pixel) + 0.5 + globals.jitter);
    deterministic_alpha = true;
    met_blend = false;
    cone_angle = globals.pixel_angle;
    let solid = trace_camera(center);
    // A path that meets something half transparent has more than this to see.
    seen_known = globals.fixed_jitter != 0u && !met_blend;
    var hit = solid;
    if (DENOISING && met_blend && hit.kind == KIND_NONE) {
        // The sky has no edges or motion to go by, but what is in front of it does.
        stop_at_layers = true;
        hit = trace_camera(center);
        stop_at_layers = false;
    }
    seen_hit = hit;

    var texel: GBuffer;
    var depth = 1.0;
    if (hit.kind == KIND_NONE) {
        // The sky is infinitely far away: only camera rotation moves it.
        let direction = vec4<f32>(center.direction, 0.0);
        texel.normal = octahedral_encode(-center.direction);
        texel.albedo_roughness = pack4x8unorm(vec4<f32>(0.0, 0.0, 0.0, 1.0));
        texel.motion = screen_motion(globals.view_proj * direction, globals.previous_view_proj * direction);
    } else {
        seen_surface = load_surface(hit, center.direction, hit.t * globals.pixel_angle);
        guided_by_layer = is_layer(instances[hit.instance]);
        let guide = follow_guide(camera_path(center, hit, seen_surface));
        let seen = guide.path;
        let first_position = center.origin + center.direction * hit.t;
        let first_clip = globals.view_proj * vec4<f32>(first_position, 1.0);
        depth = clamp(first_clip.z / first_clip.w, 0.0, 1.0);
        let glass = (instances[hit.instance].flags & FLAG_GLASS) != 0u;
        let flags = select(0u, ID_GLASS, glass) | select(0u, ID_THROUGH, guide.through);

        var albedo = vec3<f32>(1.0);
        var roughness = 1.0;
        var f0 = vec3<f32>(0.0);
        var clip: vec4<f32>;
        var previous_clip: vec4<f32>;
        let apparent = center.origin + center.direction * seen.distance;
        if (seen.hit.kind == KIND_NONE) {
            texel.normal = octahedral_encode(-center.direction);
            clip = globals.view_proj * vec4<f32>(apparent, 1.0);
            previous_clip = globals.previous_view_proj * vec4<f32>(seen_before(seen, center.direction), 1.0);
            texel.object_id = flags;
        } else {
            var position = seen.surface.position;
            var before: vec3<f32>;
            if (guide.through) {
                position = apparent;
                before = seen_before(seen, center.direction);
            } else {
                before = position_before(hit);
            }
            clip = globals.view_proj * vec4<f32>(position, 1.0);
            previous_clip = globals.previous_view_proj * vec4<f32>(before, 1.0);
            texel.normal = octahedral_encode(seen.surface.normal);
            albedo = seen.surface.base_color * (1.0 - seen.surface.metallic);
            roughness = sqrt(seen.surface.alpha);
            f0 = mix(vec3<f32>(0.04), seen.surface.base_color, seen.surface.metallic) * guide.tint;
            if (guide.through) {
                albedo *= guide.tint;
                if (max_component(seen.surface.emissive) > 0.0 || max_component(albedo) < 0.02) {
                    albedo = vec3<f32>(1.0);
                }
            }
            // The denoiser keeps light divided by this, also that of half transparent
            // things in front, which a black surface must not swallow.
            if (DENOISING) { albedo = max(albedo, vec3<f32>(0.02)); }
            texel.object_id = motion[seen.hit.instance].object_id | flags;
        }
        texel.depth = clip.w;
        texel.albedo_roughness = pack4x8unorm(vec4<f32>(sqrt(albedo), roughness));
        if (DENOISING) { texel.specular_f0 = pack4x8unorm(vec4<f32>(sqrt(f0), 0.0)); }
        texel.motion = screen_motion(clip, previous_clip);
        texel.previous_depth = previous_clip.w;
        if (DENOISING) {
            // Glass reflects as well as it shows what is behind.
            var shiny = seen;
            if (glass) { shiny = camera_path(center, hit, seen_surface); }
            var reflected = texel.motion;
            if (shiny.hit.kind != KIND_NONE && shiny.surface.alpha < 0.09) {
                let image = mirrored(shiny);
                let place = center.origin + center.direction * image.distance;
                let now = globals.view_proj * vec4<f32>(place, 1.0);
                let before = globals.previous_view_proj * vec4<f32>(seen_before(image, center.direction), 1.0);
                reflected = screen_motion(now, before);
                if (!glass && !guide.through && is_guided_by_reflection(shiny.surface)) {
                    // The depth tells what the reflection has just uncovered.
                    texel.motion = reflected;
                    texel.depth = now.w;
                    texel.previous_depth = before.w;
                }
            }
            texel.specular_motion = pack2x16float(clamp(reflected, vec2<f32>(-6.0e4), vec2<f32>(6.0e4)));
        }
    }
    deterministic_alpha = false;
    gbuffer[index] = texel;
    // Depth for what is drawn on top must not jitter.
    if (globals.fixed_jitter != 0u) { depth = centre_depth(pixel, solid); }
    scene_depth[index] = depth;
}

// Half transparent surfaces that are lit one by one where the camera sees through them.
// Beyond those, each path chooses at random whether to see one.
const LAYERS: u32 = 4u;

@compute @workgroup_size(8, 8, 1)
fn trace_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= globals.size.x || id.y >= globals.size.y) { return; }
    let pixel = id.xy;
    let index = pixel.y * globals.size.x + pixel.x;

    if (globals.sample_index == 0u) { write_gbuffer(pixel, index); }

    var sum = vec3<f32>(0.0);
    var diffuse = vec3<f32>(0.0);
    var specular = vec3<f32>(0.0);
    var emission = vec3<f32>(0.0);
    var specular_distance = 0.0;
    var seen_distance = 0.0;
    var mover = 0.0;
    var moving_shadow = 0.0;
    // For pixels guided by what is seen through them, all light is filtered as the
    // diffuse signal.
    var through = false;
    var seen_albedo = vec3<f32>(1.0);
    let layered = DENOISING && !seen_known;
    var layers_albedo = vec3<f32>(0.0);
    if (DENOISING) {
        let texel = gbuffer[index];
        through = (texel.object_id & ID_THROUGH) != 0u;
        seen_albedo = decoded_albedo(texel.albedo_roughness);
    }
    for (var i = 0u; i < globals.samples_per_frame; i++) {
        stay_together(pixel / 8u, globals.sample_index + i);
        seed_rng(pixel, globals.sample_index + i);
        var offset = random2();
        if (globals.fixed_jitter != 0u) { offset = 0.5 + globals.jitter; }
        let ray = through_lens(camera_ray(vec2<f32>(pixel) + offset));
        // How much of what is behind the layers so far still shows.
        var share = 1.0;
        var start = ray.origin;
        for (var layer = 0u; layer <= LAYERS && share > 0.001; layer++) {
            var cover = 1.0;
            if (layered) {
                cone_width = 0.0;
                stop_at_layers = layer < LAYERS;
                seen_hit = trace_camera(Ray(start, ray.direction));
                stop_at_layers = false;
                seen_known = true;
                if (seen_hit.kind != KIND_NONE) {
                    seen_hit.t += dot(start - ray.origin, ray.direction);
                    seen_surface = load_surface(seen_hit, ray.direction, seen_hit.t * globals.pixel_angle);
                    start = offset_origin(seen_surface.position, -seen_surface.geometric_normal);
                    let instance = instances[seen_hit.instance];
                    if (layer < LAYERS && is_layer(instance)) {
                        cover = candidate_opacity(instance, seen_hit.primitive, seen_hit.barycentrics);
                    }
                }
            }
            let weight = share * cover;
            share -= weight;
            // Glass is followed both ways, instead of picking one at random, when
            // there is a denoiser to keep them apart.
            for (var half = SPLIT_REFLECT; half <= select(SPLIT_REFLECT, SPLIT_TRANSMIT, DENOISING); half++) {
                let path = path_radiance(ray, select(SPLIT_NONE, half, DENOISING));
                // A single NaN would stay in the running average forever.
                if (all(path.radiance >= vec3<f32>(0.0)) && all(path.radiance < vec3<f32>(1.0e8))) {
                    let radiance = path.radiance;
                    let seen = fog_to(globals.camera_position.xyz, ray.origin + ray.direction * path.seen_distance);
                    sum += weight * (radiance * seen.a + seen.rgb);
                    if (SPLIT_SIGNALS) {
                        let reflected = path.did_split && half == SPLIT_REFLECT;
                        if (reflected) {
                            specular += weight * path.radiance;
                        } else if (through) {
                            diffuse += weight * path.radiance;
                        } else {
                            diffuse += weight * select(path.diffuse, path.diffuse * path.albedo, DENOISING);
                            emission += weight * path.emission;
                            specular += weight * max(path.radiance - path.emission - path.diffuse * path.albedo, vec3<f32>(0.0));
                        }
                        if (reflected || !path.did_split) { specular_distance += weight * path.specular_distance; }
                        if (!reflected) { seen_distance += weight * path.seen_distance; }
                        mover = max(mover, path.mover);
                        if (path.moving_shadow && !reflected) { moving_shadow += weight; }
                        if (layered && !reflected) {
                            // The G-buffer's does not change from frame to frame, as it
                            // may here among particles.
                            layers_albedo += weight * select(path.albedo, seen_albedo, cover >= 1.0 && !guided_by_layer);
                        }
                    }
                }
                if (!path.did_split) { break; }
            }
        }
    }
    var previous = vec4<f32>(0.0);
    if (globals.sample_index > 0u) { previous = accumulation[index]; }
    accumulation[index] = previous + vec4<f32>(sum, f32(globals.samples_per_frame));

    if (SPLIT_SIGNALS) {
        let scale = 1.0 / f32(globals.samples_per_frame);
        gbuffer[index].moving_shadow = moving_shadow * scale;
        if (layered) {
            // The layers' edges have to show in it.
            let roughness = unpack4x8unorm(gbuffer[index].albedo_roughness).a;
            let packed = pack4x8unorm(vec4<f32>(sqrt(max(layers_albedo * scale, vec3<f32>(0.02))), roughness));
            gbuffer[index].albedo_roughness = packed;
            seen_albedo = decoded_albedo(packed);
        }
        signals[index] = Signals(
            vec4<f32>(diffuse / seen_albedo * scale, mover),
            vec4<f32>(specular * scale, specular_distance * scale),
            vec4<f32>(emission * scale, seen_distance * scale),
        );
    }
}
