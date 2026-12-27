
// ---- Caustics ------------------------------------------------------------
//
// Paths from the camera never find a lamp through curved glass. So photons are
// sent from the lights at what bends or mirrors them, and followed to the first
// other surface. Cells on the surfaces collect them, for `path_radiance` to look up:
// small ones where many photons arrive and up close, larger ones elsewhere.

// What a light sends at one object.
struct Beam {
    // A sphere around the object.
    center: vec3<f32>,
    radius: f32,
    // One of `lights`, or `GLOWING`.
    light: u32,
    instance: u32,
    first_photon: u32,
    photons: u32,
    // Of the glowing object.
    first_triangle: u32,
    last_triangle: u32,
    // Range of their cumulative probabilities.
    cdf_from: f32,
    cdf_to: f32,
};

const GLOWING: u32 = 0xffffffffu;

// Buckets of four cells: their keys, or 0 for those that are free, then their light in
// red, in green and in blue.
@group(0) @binding(15) var<storage, read_write> caustic_cells: array<atomic<u32>>;
// The same, for paths to look up: plain reads are far cheaper than atomic ones. An entry
// point can use only one of the two.
@group(0) @binding(15) var<storage, read_write> lit_cells: array<vec4<u32>>;
@group(0) @binding(16) var<storage, read> beams: array<Beam>;
// How much each part of the beams lights near the camera. The first half is what this
// frame's photons are aimed with, the second what they learn for the next.
@group(0) @binding(18) var<storage, read_write> guides: array<atomic<u32>>;

// A guide has a grid of 2 by 2 parts, then one twice as fine, and so on.
const GUIDE_LEVELS: u32 = 5u;
const GUIDE_WORDS: u32 = 1364u;
// Share of the photons that go anywhere, to find what is new.
const UNGUIDED: f32 = 0.3;
const GUIDE_KEPT: f32 = 0.9;
// What the photons of a beam can teach in a frame. All frames together fit a word.
const GUIDE_UNITS: f32 = 1.0e8;

// Cells that share a hash.
const CELLS_PER_BUCKET: u32 = 4u;
const BUCKET_WORDS: u32 = 16u;
// `CELLS` in `caustics.rs`, in buckets.
const BUCKETS: u32 = 262144u;
// Light is counted in whole numbers of this fraction.
const CELL_UNIT: f32 = 1.0 / 4096.0;

// A point on a surface as seen along an axis.
struct Projected {
    position: vec2<f32>,
    height: f32,
    // How the surface's height changes across.
    slope: vec2<f32>,
    face: u32,
    // How much larger surfaces are than they look from there, inverted.
    cosine: f32,
};

fn project(position: vec3<f32>, normal: vec3<f32>, axis: u32) -> Projected {
    let p = vec3<f32>(position[axis], position[(axis + 1u) % 3u], position[(axis + 2u) % 3u]);
    let n = vec3<f32>(normal[axis], normal[(axis + 1u) % 3u], normal[(axis + 2u) % 3u]);
    return Projected(p.yz, p.x, -n.yz / n.x, axis * 2u + select(0u, 1u, n.x < 0.0), abs(n.x));
}

// The axis that a surface faces most.
fn main_axis(normal: vec3<f32>) -> u32 {
    let a = abs(normal);
    if (a.x >= a.y && a.x >= a.z) { return 0u; }
    return select(2u, 1u, a.y >= a.z);
}

// Cells are 2^level wide. The smallest ones look the same size everywhere.
fn finest_level(position: vec3<f32>) -> f32 {
    return log2(max(distance(position, globals.camera_position.xyz), 1.0e-6) * globals.caustic_cell_angle);
}

// How many sizes of cells there can be in one place.
const CELL_LEVELS: f32 = 8.0;

// A cell's bucket, and its key. Cells are twice as high as wide, and `up` is how many of
// them to look above the surface.
fn cell_place(level: f32, point: Projected, cell: vec2<f32>, up: f32) -> vec2<u32> {
    let size = exp2(level);
    // At the middle of the cell, so that all of a sloped surface shares it.
    let height = point.height + dot(point.slope, (cell + 0.5) * size - point.position);
    let layer = floor(height / (2.0 * size) + up);
    var hash = pcg(bitcast<u32>(i32(cell.x)));
    hash = pcg(hash ^ bitcast<u32>(i32(cell.y)));
    hash = pcg(hash ^ bitcast<u32>(i32(layer)));
    hash = pcg(hash ^ (bitcast<u32>(i32(level)) * 8u + point.face));
    return vec2<u32>(hash % BUCKETS, pcg(hash ^ 0x9e3779b9u) | 1u);
}

// Which cell of the bucket it is, if any.
fn find_cell(place: vec2<u32>) -> vec4<bool> {
    return lit_cells[place.x * 4u] == vec4<u32>(place.y);
}

fn light_in_cell(place: vec2<u32>, found: vec4<bool>) -> vec3<f32> {
    let colors = place.x * 4u + 1u;
    return vec4<f32>(found) * mat3x4<f32>(
        vec4<f32>(lit_cells[colors]), vec4<f32>(lit_cells[colors + 1u]), vec4<f32>(lit_cells[colors + 2u]));
}

fn add_to_cell(level: f32, point: Projected, up: f32, light: vec3<f32>) {
    let place = cell_place(level, point, floor(point.position / exp2(level)), up);
    let first = place.x * BUCKET_WORDS;
    var word = 0xffffffffu;
    for (var i = 0u; i < CELLS_PER_BUCKET; i++) {
        if (atomicLoad(&caustic_cells[first + i]) == place.y) {
            word = first + i;
            break;
        }
    }
    for (var i = 0u; i < CELLS_PER_BUCKET && word == 0xffffffffu; i++) {
        let claim = atomicCompareExchangeWeak(&caustic_cells[first + i], 0u, place.y);
        if (claim.exchanged || claim.old_value == place.y) { word = first + i; }
    }
    if (word == 0xffffffffu) { return; }
    // Rounded at random, so that faint light adds up too.
    let units = vec3<u32>(min(light / CELL_UNIT + random(), vec3<f32>(1.0e8)));
    if (units.x > 0u) { atomicAdd(&caustic_cells[word + CELLS_PER_BUCKET], units.x); }
    if (units.y > 0u) { atomicAdd(&caustic_cells[word + 2u * CELLS_PER_BUCKET], units.y); }
    if (units.z > 0u) { atomicAdd(&caustic_cells[word + 3u * CELLS_PER_BUCKET], units.z); }
}

// Focused light that arrives at a surface. `exact` blends the cells around it;
// otherwise it is one of them, picked at random.
fn caustic_light(surface: Surface, exact: bool) -> vec3<f32> {
    let point = project(surface.position, surface.geometric_normal, main_axis(surface.geometric_normal));
    let finest = finest_level(surface.position);
    let first = floor(finest);
    let last = min(ceil(max(finest, log2(globals.caustic_cell_size))), first + CELL_LEVELS - 1.0);
    var light = vec3<f32>(0.0);
    for (var level = first; level <= last; level += 1.0) {
        let at = point.position / exp2(level);
        if (!exact) {
            let place = cell_place(level, point, floor(at + random2() - 0.5), 0.0);
            let found = find_cell(place);
            if (any(found)) { light += light_in_cell(place, found); }
            continue;
        }
        let corner = floor(at - 0.5);
        let a = cell_place(level, point, corner, 0.0);
        let b = cell_place(level, point, corner + vec2<f32>(1.0, 0.0), 0.0);
        let c = cell_place(level, point, corner + vec2<f32>(0.0, 1.0), 0.0);
        let d = cell_place(level, point, corner + 1.0, 0.0);
        // All four are read before any is used, so that the GPU waits for memory only once.
        let in_a = find_cell(a);
        let in_b = find_cell(b);
        let in_c = find_cell(c);
        let in_d = find_cell(d);
        if (!any(in_a | in_b | in_c | in_d)) { continue; }
        let f = at - 0.5 - corner;
        light += mix(
            mix(light_in_cell(a, in_a), light_in_cell(b, in_b), f.x),
            mix(light_in_cell(c, in_c), light_in_cell(d, in_d), f.x),
            f.y,
        );
    }
    return light * CELL_UNIT * globals.caustic_scale;
}

// Lets the light of earlier frames fade, and frees the cells that have none. Also gets
// the guides ready.
@compute @workgroup_size(64)
fn fade_cells(@builtin(global_invocation_id) id: vec3<u32>) {
    let learned = arrayLength(&guides) / 2u;
    if (id.x < learned) {
        let light = atomicLoad(&guides[learned + id.x]);
        atomicStore(&guides[id.x], light);
        atomicStore(&guides[learned + id.x], u32(f32(light) * GUIDE_KEPT));
    }
    let key = id.x / CELLS_PER_BUCKET * BUCKET_WORDS + id.x % CELLS_PER_BUCKET;
    if (key >= arrayLength(&caustic_cells) || atomicLoad(&caustic_cells[key]) == 0u) { return; }
    var left = 0u;
    for (var color = 1u; color < 4u; color++) {
        let word = key + color * CELLS_PER_BUCKET;
        let light = u32(f32(atomicLoad(&caustic_cells[word])) * globals.caustic_kept);
        atomicStore(&caustic_cells[word], light);
        left |= light;
    }
    if (left == 0u) { atomicStore(&caustic_cells[key], 0u); }
}

// The first word of a level of a beam's guide.
fn guide_level(beam: u32, level: u32) -> u32 {
    return beam * GUIDE_WORDS + ((1u << (2u * level)) - 4u) / 3u;
}

struct Aim {
    u: vec2<f32>,
    // How many more photons go there than if all went anywhere.
    density: f32,
};

// Moves photons that are spread evenly to where a beam's guide has seen light.
fn aim(beam: u32, u: vec2<f32>) -> Aim {
    let guided = random() >= UNGUIDED;
    var part = vec2<u32>(0u);
    // Within the part.
    var place = u;
    var density = 1.0;
    for (var level = 1u; level <= GUIDE_LEVELS; level++) {
        part *= 2u;
        let word = guide_level(beam, level) + (part.y << level) + part.x;
        var light = vec4<f32>(
            f32(atomicLoad(&guides[word])),
            f32(atomicLoad(&guides[word + 1u])),
            f32(atomicLoad(&guides[word + (1u << level)])),
            f32(atomicLoad(&guides[word + (1u << level) + 1u])),
        );
        if (max(max(light.x, light.y), max(light.z, light.w)) <= 0.0) { light = vec4<f32>(1.0); }
        let columns = light.xy + light.zw;
        let left = select(0.5, columns.x / (columns.x + columns.y), guided);
        let right = place.x >= left;
        let column = select(light.xz, light.yw, right);
        let low = select(0.5, column.x / (column.x + column.y), guided);
        let high = place.y >= low;
        place.x = select(place.x / left, (place.x - left) / (1.0 - left), right);
        place.y = select(place.y / low, (place.y - low) / (1.0 - low), high);
        place = min(place, vec2<f32>(0.99999994));
        part += vec2<u32>(select(0u, 1u, right), select(0u, 1u, high));
        density *= 4.0 * select(column.x, column.y, high) / (columns.x + columns.y);
    }
    let parts = f32(1u << GUIDE_LEVELS);
    return Aim((vec2<f32>(part) + place) / parts, mix(density, 1.0, UNGUIDED));
}

fn teach_guide(beam: u32, u: vec2<f32>, light: f32) {
    let units = u32(light * GUIDE_UNITS + random());
    if (units == 0u) { return; }
    for (var level = 1u; level <= GUIDE_LEVELS; level++) {
        let part = min(vec2<u32>(u * f32(1u << level)), vec2<u32>((1u << level) - 1u));
        atomicAdd(&guides[arrayLength(&guides) / 2u + guide_level(beam, level) + (part.y << level) + part.x], units);
    }
}

struct Photon {
    ray: Ray,
    energy: vec3<f32>,
};

// The cone of directions that lead into the sphere around an object, as the cosine at
// its edge.
fn cone_to(beam: Beam, away: f32) -> f32 {
    if (away <= beam.radius * 1.001) { return -1.0; }
    return sqrt(1.0 - (beam.radius * beam.radius) / (away * away));
}

fn sample_cone(axis: vec3<f32>, cos_edge: f32, u: vec2<f32>) -> vec3<f32> {
    let disk = sample_disk(u);
    let down = dot(disk, disk) * (1.0 - cos_edge);
    // The height above the disk is 1 - down.
    return basis(axis) * vec3<f32>(disk * sqrt((1.0 - cos_edge) * (2.0 - down)), 1.0 - down);
}

// From anywhere on a glowing object.
fn emit_from_surface(beam: Beam, u: vec2<f32>) -> Photon {
    let picked = pick_emitter(beam.first_triangle, beam.last_triangle, mix(beam.cdf_from, beam.cdf_to, random()));
    let light = emissive_triangles[picked];
    let instance = instances[light.instance];
    var at = random2();
    if (at.x + at.y > 1.0) { at = vec2<f32>(1.0) - at; }
    let point = light.v0 + light.e1 * at.x + light.e2 * at.y;
    let to_center = beam.center - point;
    let away = length(to_center);
    let cos_edge = cone_to(beam, away);
    var photon: Photon;
    photon.ray.direction = sample_cone(to_center / max(away, 1.0e-6), cos_edge, u);
    let normal = front_normal(instance, light.e1, light.e2);
    var cosine = dot(normal, photon.ray.direction);
    let side = select(-1.0, 1.0, cosine > 0.0);
    if ((instance.flags & FLAG_BILLBOARD) != 0u) {
        cosine = 1.0;
    } else if (cosine < 0.0 && (instance.flags & FLAG_DOUBLE_SIDED) == 0u) {
        return photon;
    }
    photon.ray.origin = offset_origin(point, normal * side);
    let density = instance.light_pdf / max(beam.cdf_to - beam.cdf_from, 1.0e-9);
    photon.energy = emission_at(light, at) * abs(cosine) * 2.0 * PI * (1.0 - cos_edge) / (density * f32(beam.photons));
    return photon;
}

// Point `index` of some that cover a square evenly (Roberts' R2 sequence).
fn even_point(beam: u32, index: u32) -> vec2<f32> {
    let shift = pcg(beam + pcg(globals.sample_index + pcg(globals.seed)));
    let bits = vec2<u32>(index * 3242174889u + shift, index * 2447445414u + pcg(shift));
    return min(vec2<f32>(bits) * 2.3283064e-10, vec2<f32>(0.99999994));
}

// The photon of a beam at `u`, if they are spread evenly.
fn emit_photon(beam: Beam, u: vec2<f32>) -> Photon {
    if (beam.light == GLOWING) { return emit_from_surface(beam, u); }
    let light = lights[beam.light];
    let blur = sample_disk(random2());
    var photon: Photon;
    if (light.kind == LIGHT_DIRECTIONAL) {
        let frame = basis(-light.direction);
        let target_point = beam.center + frame * vec3<f32>(sample_disk(u) * beam.radius, 0.0);
        photon.ray.direction = -normalize(frame * vec3<f32>(blur * globals.sun_radius, 1.0));
        photon.ray.origin = target_point - photon.ray.direction * 1000.0;
        photon.energy = light.radiance * PI * beam.radius * beam.radius / f32(beam.photons);
        return photon;
    }
    // Into the cone around the object, or the whole one of a narrower spot light.
    let to_center = beam.center - light.position;
    let away = length(to_center);
    var axis = to_center / max(away, 1.0e-6);
    var cos_edge = cone_to(beam, away);
    if (light.kind == LIGHT_SPOT && light.cos_outer > cos_edge) {
        axis = light.direction;
        cos_edge = light.cos_outer;
    }
    photon.ray.direction = sample_cone(axis, cos_edge, u);
    photon.ray.origin = light.position + basis(axis) * vec3<f32>(blur * min(globals.light_radius, away * 0.5), 0.0);
    photon.energy = light.radiance * 2.0 * PI * (1.0 - cos_edge) / f32(beam.photons);
    if (light.kind == LIGHT_SPOT) {
        let cone = clamp((dot(photon.ray.direction, light.direction) - light.cos_outer) / max(light.cos_inner - light.cos_outer, 0.001), 0.0, 1.0);
        photon.energy *= cone * cone;
    }
    return photon;
}

@compute @workgroup_size(64)
fn trace_photons(@builtin(global_invocation_id) id: vec3<u32>) {
    var low = 0u;
    var high = globals.beam_count - 1u;
    while (low < high) {
        let middle = (low + high + 1u) / 2u;
        if (beams[middle].first_photon <= id.x) { low = middle; } else { high = middle - 1u; }
    }
    let beam = beams[low];
    let index = id.x - beam.first_photon;
    if (index >= beam.photons) { return; }
    seed_rng(vec2<u32>(id.x, 0x5bd1e995u), globals.sample_index);
    let aimed = aim(low, even_point(low, index));
    let photon = emit_photon(beam, aimed.u);
    var ray = photon.ray;
    var energy = photon.energy / aimed.density;
    var bent = false;
    var travelled = 0.0;
    for (var i = 0u; i < 10u && max_component(energy) > 0.0; i++) {
        let hit = trace(ray.origin, ray.direction, MASK_SHADOWS);
        if (hit.kind == KIND_NONE) { return; }
        travelled += hit.t;
        let surface = load_surface(hit, ray.direction, 0.0);
        let glass = (surface.flags & FLAG_GLASS) != 0u;
        if ((surface.flags & FLAG_CAUSTIC) == 0u) {
            if (glass) {
                // As in `visibility`.
                let thin = (surface.flags & FLAG_THIN) != 0u;
                energy *= 0.96 * select(sqrt(surface.base_color), surface.base_color, thin);
                ray.origin = offset_origin(surface.position, -surface.geometric_normal);
                continue;
            }
            // Light that came straight is not this pass's to add.
            if (!bent) { return; }
            if (beam.light != GLOWING) { energy *= range_attenuation(travelled, lights[beam.light].range); }
            let away = max(distance(surface.position, globals.camera_position.xyz), 1.0);
            let share = 1.0 / (f32(beam.photons) * aimed.density);
            teach_guide(low, aimed.u, share / (away * away));

            // Large enough for several photons, but no smaller than one can see.
            let finest = finest_level(surface.position);
            let wanted = log2(beam.radius * sqrt(PI * globals.photons_per_cell * share));
            let level = min(floor(max(finest, wanted) + random()), floor(finest) + CELL_LEVELS - 1.0);
            let size = exp2(level);
            let normal = abs(surface.geometric_normal);
            // Curved surfaces go on in the cells above or below, and in those of another
            // axis. Light near there is added to both, or dark lines would show.
            for (var axis = 0u; axis < 3u; axis++) {
                if (normal[axis] < 0.7 * max_component(normal)) { continue; }
                let point = project(surface.position, surface.geometric_normal, axis);
                let light = energy * point.cosine / (size * size);
                add_to_cell(level, point, -0.5, light);
                add_to_cell(level, point, 0.5, light);
            }
            return;
        }
        // Other beams send the photons that meet another object first.
        if (!bent && hit.instance != beam.instance) { return; }
        bent = true;
        let v = -ray.direction;
        if (glass) {
            let sample = sample_glass(surface, v, SPLIT_NONE);
            energy *= sample.weight;
            ray.direction = sample.direction;
            ray.origin = offset_origin(surface.position, surface.geometric_normal * select(1.0, -1.0, sample.transmitted));
        } else {
            let frame = basis(surface.normal);
            let nov = dot(surface.normal, v);
            if (nov <= 1.0e-4) { return; }
            let h = frame * sample_ggx_half(v * frame, surface.alpha, random2());
            let l = reflect(-v, h);
            let nol = dot(surface.normal, l);
            if (nol <= 0.0 || dot(surface.geometric_normal, l) <= 0.0) { return; }
            let a2 = surface.alpha * surface.alpha;
            energy *= fresnel_schlick(max(dot(v, h), 0.0), specular_f0(surface)) * ggx_g2(nov, nol, a2) / ggx_g1(nov, a2);
            ray.direction = l;
            ray.origin = offset_origin(surface.position, surface.geometric_normal);
        }
    }
}
