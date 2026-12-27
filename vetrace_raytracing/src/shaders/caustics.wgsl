
// ---- Caustics ------------------------------------------------------------
//
// Paths from the camera never find a lamp through curved glass. So photons are
// sent from the lights at what bends or mirrors them, and followed to the first
// other surface. Cells on the surfaces collect them, small ones up close and larger
// ones far away, for `path_radiance` to look up.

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

// Four words for each: a key, or 0 if it is free, and the light in each color.
@group(0) @binding(15) var<storage, read_write> caustic_cells: array<atomic<u32>>;
@group(0) @binding(16) var<storage, read> beams: array<Beam>;

const CELL_WORDS: u32 = 4u;
// Cells that share a hash.
const CELLS_PER_BUCKET: u32 = 4u;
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

// Cells are 2^level wide.
fn cell_level(position: vec3<f32>) -> f32 {
    let away = distance(position, globals.camera_position.xyz);
    return log2(max(away * globals.caustic_cell_angle, globals.caustic_cell_size));
}

// The first word of a cell's bucket, and its key. Cells are twice as high as wide, and
// `up` is how many of them to look above the surface.
fn cell_place(level: f32, point: Projected, cell: vec2<f32>, up: f32) -> vec2<u32> {
    let size = exp2(level);
    // At the middle of the cell, so that all of a sloped surface shares it.
    let height = point.height + dot(point.slope, (cell + 0.5) * size - point.position);
    let layer = floor(height / (2.0 * size) + up);
    var hash = pcg(bitcast<u32>(i32(cell.x)));
    hash = pcg(hash ^ bitcast<u32>(i32(cell.y)));
    hash = pcg(hash ^ bitcast<u32>(i32(layer)));
    hash = pcg(hash ^ (bitcast<u32>(i32(level)) * 8u + point.face));
    let buckets = arrayLength(&caustic_cells) / (CELL_WORDS * CELLS_PER_BUCKET);
    return vec2<u32>((hash % buckets) * CELL_WORDS * CELLS_PER_BUCKET, pcg(hash ^ 0x9e3779b9u) | 1u);
}

fn cell_light(level: f32, point: Projected, cell: vec2<f32>) -> vec3<f32> {
    let place = cell_place(level, point, cell, 0.0);
    var light = vec3<f32>(0.0);
    for (var i = 0u; i < CELLS_PER_BUCKET; i++) {
        let word = place.x + i * CELL_WORDS;
        if (atomicLoad(&caustic_cells[word]) != place.y) { continue; }
        light += vec3<f32>(
            f32(atomicLoad(&caustic_cells[word + 1u])),
            f32(atomicLoad(&caustic_cells[word + 2u])),
            f32(atomicLoad(&caustic_cells[word + 3u])),
        );
    }
    return light;
}

fn add_to_cell(level: f32, point: Projected, up: f32, light: vec3<f32>) {
    let place = cell_place(level, point, floor(point.position / exp2(level)), up);
    var word = 0xffffffffu;
    for (var i = 0u; i < CELLS_PER_BUCKET; i++) {
        if (atomicLoad(&caustic_cells[place.x + i * CELL_WORDS]) == place.y) {
            word = place.x + i * CELL_WORDS;
            break;
        }
    }
    for (var i = 0u; i < CELLS_PER_BUCKET && word == 0xffffffffu; i++) {
        let claim = atomicCompareExchangeWeak(&caustic_cells[place.x + i * CELL_WORDS], 0u, place.y);
        if (claim.exchanged || claim.old_value == place.y) { word = place.x + i * CELL_WORDS; }
    }
    if (word == 0xffffffffu) { return; }
    // Rounded at random, so that faint light adds up too.
    let units = vec3<u32>(min(light / CELL_UNIT + random(), vec3<f32>(1.0e8)));
    if (units.x > 0u) { atomicAdd(&caustic_cells[word + 1u], units.x); }
    if (units.y > 0u) { atomicAdd(&caustic_cells[word + 2u], units.y); }
    if (units.z > 0u) { atomicAdd(&caustic_cells[word + 3u], units.z); }
}

// Focused light that arrives at a surface. `exact` blends the cells around it;
// otherwise it is one of them, picked at random.
fn caustic_light(surface: Surface, exact: bool) -> vec3<f32> {
    let point = project(surface.position, surface.geometric_normal, main_axis(surface.geometric_normal));
    let level = cell_level(surface.position);
    let lower = floor(level);
    let blend = level - lower;
    var light = vec3<f32>(0.0);
    if (!exact) {
        let picked = lower + select(0.0, 1.0, random() < blend);
        light = cell_light(picked, point, floor(point.position / exp2(picked) + random2() - 0.5));
    } else {
        for (var i = 0u; i < 2u; i++) {
            let picked = lower + f32(i);
            let at = point.position / exp2(picked) - 0.5;
            let corner = floor(at);
            let f = at - corner;
            let sum = mix(
                mix(cell_light(picked, point, corner), cell_light(picked, point, corner + vec2<f32>(1.0, 0.0)), f.x),
                mix(cell_light(picked, point, corner + vec2<f32>(0.0, 1.0)), cell_light(picked, point, corner + 1.0), f.x),
                f.y,
            );
            light += sum * select(1.0 - blend, blend, i == 1u);
        }
    }
    return light * CELL_UNIT * globals.caustic_scale;
}

// Lets the light of earlier frames fade, and frees the cells that have none.
@compute @workgroup_size(64)
fn fade_cells(@builtin(global_invocation_id) id: vec3<u32>) {
    let word = id.x * CELL_WORDS;
    if (word >= arrayLength(&caustic_cells) || atomicLoad(&caustic_cells[word]) == 0u) { return; }
    var left = 0u;
    for (var i = 1u; i < CELL_WORDS; i++) {
        let light = u32(f32(atomicLoad(&caustic_cells[word + i])) * globals.caustic_kept);
        atomicStore(&caustic_cells[word + i], light);
        left |= light;
    }
    if (left == 0u) { atomicStore(&caustic_cells[word], 0u); }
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
    let z = 1.0 - u.x * (1.0 - cos_edge);
    let flat = sqrt(max(1.0 - z * z, 0.0));
    let phi = 2.0 * PI * u.y;
    return basis(axis) * vec3<f32>(flat * cos(phi), flat * sin(phi), z);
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
    let normal = normalize(cross(light.e1, light.e2));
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

// Photon `index` of a beam. Together they cover it evenly (Roberts' R2 sequence).
fn emit_photon(beam: Beam, beam_index: u32, index: u32) -> Photon {
    let shift = pcg(beam_index + pcg(globals.sample_index + pcg(globals.seed)));
    let bits = vec2<u32>(index * 3242174889u + shift, index * 2447445414u + pcg(shift));
    let u = min(vec2<f32>(bits) * 2.3283064e-10, vec2<f32>(0.99999994));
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
    let photon = emit_photon(beam, low, index);
    var ray = photon.ray;
    var energy = photon.energy;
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
            let normal = abs(surface.geometric_normal);
            let level = floor(cell_level(surface.position));
            // Curved surfaces go on in the cells above or below, and in those of another
            // axis. Light near there is added to both, or dark lines would show.
            for (var axis = 0u; axis < 3u; axis++) {
                if (normal[axis] < 0.7 * max_component(normal)) { continue; }
                let point = project(surface.position, surface.geometric_normal, axis);
                for (var j = 0u; j < 2u; j++) {
                    let size = exp2(level + f32(j));
                    let light = energy * point.cosine / (size * size);
                    add_to_cell(level + f32(j), point, -0.5, light);
                    add_to_cell(level + f32(j), point, 0.5, light);
                }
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
