
// ---- Light cache ---------------------------------------------------------
//
// Cells on the surfaces remember how much light falls on them. A path that has been
// scattered widely looks the next surface up there instead of bouncing on. Some do go
// on, and tell the cell what they found. That includes what they looked up themselves,
// so light keeps bouncing from frame to frame.

// Five words for each: a key, or 0 if it is free, the light that a white surface would
// reflect in each color, and the number of samples in it.
@group(0) @binding(17) var<storage, read_write> light_cells: array<atomic<u32>>;

const LIGHT_CELL_WORDS: u32 = 5u;
const LIGHT_CELLS_PER_BUCKET: u32 = 4u;
// Whole numbers of these fractions are stored, since both fade.
const LIGHT_UNIT: f32 = 1.0 / 4096.0;
const SAMPLE_UNIT: f32 = 1.0 / 256.0;
// More would not fit, and change too slowly.
const MOST_SAMPLES: f32 = 512.0;
const MOST_LIGHT: f32 = 1024.0;
// From here on a cell is looked up.
const ENOUGH_SAMPLES: f32 = 8.0;
// Past this, fewer and fewer paths go on to add to it.
const PLENTY_OF_SAMPLES: f32 = 64.0;

// Whether the paths that look a cell up should go on anyway.
fn cell_wants_more(samples: f32) -> bool { return together.x < 0.25 * min(1.0, PLENTY_OF_SAMPLES / samples); }

// Cells are 2^level wide. At random one of the two sizes that fit best, so that there is
// no edge between them.
fn light_level(position: vec3<f32>) -> f32 {
    let away = distance(position, globals.camera_position.xyz);
    return floor(log2(max(away * globals.light_cell_angle, 1.0e-6)) + random());
}

// The first word of a cell's bucket, and its key.
fn light_place(position: vec3<f32>, normal: vec3<f32>, level: f32) -> vec2<u32> {
    // Offset, because surfaces often lie at round distances.
    let cell = vec3<i32>(floor(position / exp2(level) + 0.37));
    var hash = pcg(bitcast<u32>(cell.x));
    hash = pcg(hash ^ bitcast<u32>(cell.y));
    hash = pcg(hash ^ bitcast<u32>(cell.z));
    hash = pcg(hash ^ (bitcast<u32>(i32(level)) * 8u + project(position, normal, main_axis(normal)).face));
    let buckets = arrayLength(&light_cells) / (LIGHT_CELL_WORDS * LIGHT_CELLS_PER_BUCKET);
    return vec2<u32>((hash % buckets) * LIGHT_CELL_WORDS * LIGHT_CELLS_PER_BUCKET, pcg(hash ^ 0x9e3779b9u) | 1u);
}

// The light in a cell, and how many samples it is from.
fn light_in(place: vec2<u32>) -> vec4<f32> {
    for (var i = 0u; i < LIGHT_CELLS_PER_BUCKET; i++) {
        let word = place.x + i * LIGHT_CELL_WORDS;
        if (atomicLoad(&light_cells[word]) != place.y) { continue; }
        let samples = f32(atomicLoad(&light_cells[word + 4u])) * SAMPLE_UNIT;
        let light = vec3<f32>(
            f32(atomicLoad(&light_cells[word + 1u])),
            f32(atomicLoad(&light_cells[word + 2u])),
            f32(atomicLoad(&light_cells[word + 3u])),
        );
        return vec4<f32>(light * LIGHT_UNIT / max(samples, SAMPLE_UNIT), samples);
    }
    return vec4<f32>(0.0);
}

// The light near a surface: from a cell picked at random around it, which blurs their
// edges, or from its own at `place`.
fn known_light(surface: Surface, level: f32, place: vec2<u32>) -> vec4<f32> {
    let offset = basis(surface.geometric_normal) * vec3<f32>((random2() - 0.5) * exp2(level), 0.0);
    let near = light_in(light_place(surface.position + offset, surface.geometric_normal, level));
    if (near.w >= ENOUGH_SAMPLES) { return near; }
    return light_in(place);
}

// In a forest there are more cells than paths that come by, so most learn next to nothing.
// Cells this many levels wider learn from all paths too, and stand in for them.
const WIDER: f32 = 2.0;

// Where a path teaches: the places of a cell and of the wider one.
fn taught_places(surface: Surface, level: f32) -> vec4<u32> {
    return vec4<u32>(
        light_place(surface.position, surface.geometric_normal, level),
        light_place(surface.position, surface.geometric_normal, level + WIDER),
    );
}

fn teach(places: vec4<u32>, light: vec3<f32>) {
    teach_cell(places.xy, light);
    teach_cell(places.zw, light);
}

fn teach_cell(place: vec2<u32>, light: vec3<f32>) {
    var word = 0xffffffffu;
    for (var i = 0u; i < LIGHT_CELLS_PER_BUCKET; i++) {
        if (atomicLoad(&light_cells[place.x + i * LIGHT_CELL_WORDS]) == place.y) {
            word = place.x + i * LIGHT_CELL_WORDS;
            break;
        }
    }
    for (var i = 0u; i < LIGHT_CELLS_PER_BUCKET && word == 0xffffffffu; i++) {
        let claim = atomicCompareExchangeWeak(&light_cells[place.x + i * LIGHT_CELL_WORDS], 0u, place.y);
        if (claim.exchanged || claim.old_value == place.y) { word = place.x + i * LIGHT_CELL_WORDS; }
    }
    if (word == 0xffffffffu || f32(atomicLoad(&light_cells[word + 4u])) * SAMPLE_UNIT > MOST_SAMPLES) { return; }
    // Rounded at random, so that faint light adds up too.
    let units = vec3<u32>(min(light, vec3<f32>(MOST_LIGHT)) / LIGHT_UNIT + random());
    if (units.x > 0u) { atomicAdd(&light_cells[word + 1u], units.x); }
    if (units.y > 0u) { atomicAdd(&light_cells[word + 2u], units.y); }
    if (units.z > 0u) { atomicAdd(&light_cells[word + 3u], units.z); }
    atomicAdd(&light_cells[word + 4u], u32(1.0 / SAMPLE_UNIT));
}

// Whether how much light falls on a surface tells what it looks like. Not for glass, and
// not for metal: even when rough, that depends on where the light comes from.
fn scatters_evenly(surface: Surface) -> bool {
    return (surface.flags & FLAG_GLASS) == 0u && surface.metallic < 0.1;
}

// What such a surface reflects of the light on it. White reflects all.
fn matte_reflectance(surface: Surface) -> vec3<f32> {
    return 0.04 + 0.96 * surface.base_color;
}

// Lets earlier samples fade, and frees the cells that have none left.
@compute @workgroup_size(64)
fn fade_light(@builtin(global_invocation_id) id: vec3<u32>) {
    let word = id.x * LIGHT_CELL_WORDS;
    if (word >= arrayLength(&light_cells) || atomicLoad(&light_cells[word]) == 0u) { return; }
    seed_rng(vec2<u32>(id.x, 0x2545f491u), globals.sample_index);
    let left = f32(atomicLoad(&light_cells[word + 4u])) * globals.light_kept;
    // Paths that come by this seldom never make it know enough to be looked up.
    let samples = select(u32(left), 0u, left * SAMPLE_UNIT < 0.5);
    for (var i = 1u; i < 4u; i++) {
        let light = f32(atomicLoad(&light_cells[word + i])) * globals.light_kept + random();
        atomicStore(&light_cells[word + i], select(u32(light), 0u, samples == 0u));
    }
    atomicStore(&light_cells[word + 4u], samples);
    if (samples == 0u) { atomicStore(&light_cells[word], 0u); }
}
