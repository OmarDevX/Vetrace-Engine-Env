// Lights the cells of the fog in front of the camera, with a shadow ray to everything that
// may shine on them.

fn fog_light_from(position: vec3<f32>, v: vec3<f32>, direction: vec3<f32>, distance: f32, light: vec3<f32>, shadows: bool) -> vec3<f32> {
    if (max_component(light) <= 0.0) { return vec3<f32>(0.0); }
    let turned = light * fog_turns(v, direction);
    if (!shadows) { return turned; }
    return turned * visibility(position, direction, distance);
}

// Lamps nearly inside of a cell would make it flicker.
fn fog_lamp(light: LightSample) -> vec3<f32> { return light.radiance * min(light.distance * light.distance / 0.04, 1.0); }

// Light from the sky and from what others shine on, along a ray.
fn fog_surroundings(position: vec3<f32>, v: vec3<f32>, u: vec2<f32>) -> vec3<f32> {
    let up = 1.0 - 2.0 * u.x;
    let flat = sqrt(max(1.0 - up * up, 0.0));
    let first = vec3<f32>(flat * cos(2.0 * PI * u.y), up, flat * sin(2.0 * PI * u.y));
    var ray = Ray(position, first);
    var throughput = vec3<f32>(1.0);
    var light = vec3<f32>(0.0);
    // Of the last surface's choice of where to look. Until there is one, what glows is left
    // to `light_fog`.
    var pdf = 0.0;
    var since = 0.0;
    cone_angle = ROUGH_CONE;
    for (var bounce = 0u; bounce <= min(globals.max_bounces, 3u); bounce++) {
        let hit = trace(ray.origin, ray.direction, MASK_ALL);
        if (hit.kind == KIND_NONE) {
            light += throughput * sky_radiance(ray.direction, false);
            break;
        }
        let surface = load_surface(hit, ray.direction, hit.t * cone_angle);
        since += hit.t;
        if (max_component(surface.emissive) > 0.0) {
            var weight = 1.0;
            if (surface.light_pdf > 0.0) {
                var cosine = max(abs(dot(surface.geometric_normal, ray.direction)), 1.0e-6);
                if ((surface.flags & FLAG_BILLBOARD) != 0u) { cosine = 1.0; }
                weight = select(0.0, power_heuristic(pdf, surface.light_pdf * since * since / cosine), pdf > 0.0);
            }
            light += throughput * surface.emissive * weight;
        }
        if ((surface.flags & FLAG_GLASS) != 0u) {
            throughput *= surface.base_color;
            ray.origin = offset_origin(surface.position, -surface.geometric_normal);
            continue;
        }
        if (LIGHT_CACHE && scatters_evenly(surface)) {
            let level = light_level(surface.position);
            let known = known_light(surface, level, light_place(surface.position, surface.geometric_normal, level));
            if (known.w >= ENOUGH_SAMPLES) {
                light += throughput * matte_reflectance(surface) * known.rgb;
                break;
            }
        }
        let away = -ray.direction;
        light += throughput * direct_light(surface, away, false, 0.0).value;
        ray = Ray(offset_origin(surface.position, surface.geometric_normal), sample_bsdf(surface, away));
        let bsdf = evaluate_bsdf(surface, away, ray.direction);
        if (bsdf.pdf <= 0.0) { break; }
        throughput *= bsdf.value / bsdf.pdf;
        pdf = bsdf.pdf;
        since = 0.0;
    }
    // Evenly bright surroundings make fog as bright as its color.
    return clamp_radiance(light, 1u) * fog_turns(v, first) / FOG_BRIGHTNESS;
}

const FOG_EMITTERS: u32 = 4u;

// What glows, seen from `position`. Of a few places on glowing things, the one that does
// most here is likely to get the ray.
fn fog_glow(position: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    var total = 0.0;
    var chosen_weight = 0.0;
    var chosen: vec3<f32>;
    var chosen_way: vec3<f32>;
    for (var i = 0u; i < FOG_EMITTERS; i++) {
        let glowing = pick_glowing();
        let instance = instances[glowing.instance];
        var u = random2();
        if (u.x + u.y > 1.0) { u = vec2<f32>(1.0) - u; }
        let way = glowing.v0 + glowing.e1 * u.x + glowing.e2 * u.y - position;
        let distance = max(length(way), 0.0001);
        var facing = dot(front_normal(instance, glowing.e1, glowing.e2), -way / distance);
        if ((instance.flags & (FLAG_DOUBLE_SIDED | FLAG_BILLBOARD)) != 0u) { facing = abs(facing); }
        let sent = emission_at(glowing, u) * max(facing, 0.0) / (instance.light_pdf * max(distance * distance, 0.04));
        let weight = luminance(sent) * fog_turns(v, way / distance);
        total += weight;
        if (weight > 0.0 && random() * total < weight) {
            chosen = sent;
            chosen_way = way;
            chosen_weight = weight;
        }
    }
    if (chosen_weight <= 0.0) { return vec3<f32>(0.0); }
    let distance = max(length(chosen_way), 0.0001);
    return total / chosen_weight / f32(FOG_EMITTERS) * fog_light_from(position, v, chosen_way / distance, distance * 0.9995, chosen, true);
}

// Where in the cells a look is.
fn fog_look_place(look: u32) -> vec3<f32> {
    return fract(fog.jitter.xyz + f32(look) * vec3<f32>(0.4142136, 0.7320508, 0.2360680));
}

// How many slices away the camera sees something that light can't get through. What moves
// doesn't count, since the fog behind it soon shows.
fn fog_wall(at: vec2<f32>) -> f32 {
    let camera = fog.camera_position.xyz;
    let way = normalize(fog_position(vec3<f32>(at, f32(FOG_CELLS.z))) - camera);
    var distance = 0.0;
    deterministic_alpha = true;
    for (var i = 0u; i < 8u; i++) {
        let hit = trace(camera + way * distance, way, MASK_CAMERA);
        if (hit.kind == KIND_NONE) { break; }
        distance += hit.t;
        if ((instances[hit.instance].flags & (FLAG_GLASS | FLAG_ALPHA_BLEND)) == 0u && motion[hit.instance].moved == 0u) {
            deterministic_alpha = false;
            return sqrt(distance * dot(way, fog.forward.xyz) / FOG_REACH) * f32(FOG_CELLS.z);
        }
        distance += max(distance * 0.0001, 0.0001);
    }
    deterministic_alpha = false;
    return FOG_NO_WALL;
}

// Of each of the four columns of cells in a workgroup, for each look, and in the middle.
var<workgroup> fog_walls: array<array<f32, 5>, 4>;

@compute @workgroup_size(2, 2, 64)
fn light_fog(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>) {
    let column = local.y * 2u + local.x;
    if (local.z < 5u) {
        fog_walls[column][local.z] = fog_wall(vec2<f32>(id.xy) + select(vec2<f32>(0.5), fog_look_place(local.z).xy, local.z < 4u));
    }
    workgroupBarrier();

    // Every cell starts somewhere else, and then looks evenly in all directions.
    rng_state = pcg(id.x + pcg(id.y + pcg(id.z)));
    let start = random2();
    seed_rng(id.xy, (globals.sample_index + 1u) * FOG_CELLS.z + id.z);

    // Cells that have just come into view have some catching up to do.
    let wall = fog_walls[column][4];
    let past = fog_past(id, wall);
    let looks = select(1u, 4u, past.looks < 1.0 && fog.previous_position.w > 0.0);
    var light = vec3<f32>(0.0);
    var soft = vec3<f32>(0.0);
    for (var look = 0u; look < looks; look++) {
        let place = fog_look_place(look);
        let position = fog_look(id, place, fog_walls[column][look]);
        let v = normalize(position - fog.camera_position.xyz);
        soft += fog_surroundings(position, v, fract(start + place.xy));
        if (globals.emitter_count > 0u) { soft += fog_glow(position, v); }

        // The sun, and one of the lamps, picked by how much it does here.
        var total = 0.0;
        var chosen: LightSample;
        var chosen_weight = 0.0;
        for (var i = 0u; i < globals.light_count; i++) {
            let sample = sample_light(lights[i], position, random2());
            if (lights[i].kind == LIGHT_DIRECTIONAL) {
                light += fog_light_from(position, v, sample.direction, sample.distance, sample.radiance, sample.casts_shadows);
                continue;
            }
            let weight = luminance(fog_lamp(sample)) * fog_turns(v, sample.direction);
            total += weight;
            if (weight > 0.0 && random() * total < weight) {
                chosen = sample;
                chosen_weight = weight;
            }
        }
        if (chosen_weight > 0.0) {
            light += total / chosen_weight
                * fog_light_from(position, v, chosen.direction, chosen.distance * 0.9999, fog_lamp(chosen), chosen.casts_shadows);
        }
    }
    keep_fog_light(id, past, light / f32(looks), soft / f32(looks), f32(looks), wall);
}
