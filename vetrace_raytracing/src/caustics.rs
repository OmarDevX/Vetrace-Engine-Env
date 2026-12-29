//! Plans which photons to send from which light at which object, for
//! `caustics.wgsl`.

use std::collections::HashMap;

use glam::Vec3;
use vetrace_render::extension::wgpu;

use crate::path_tracer::{storage_buffer, TableBuffer};
use crate::scene::*;

/// Collects the light: 16 bytes for each of about a million cells. `BUCKETS` in
/// `caustics.wgsl` hold four each.
const CELLS: u64 = 1 << 20;
/// What the beams of glowing objects have for a light.
const GLOWING: u32 = u32::MAX;
/// Objects that light bends in or is mirrored by, and what lights send at them.
const MAX_CASTERS: usize = 64;
const MAX_BEAMS: usize = 256;
/// Photons are sent in groups of this many.
const GROUP: u32 = 64;
/// Leaves room under the 65535 groups that GPUs take for each beam to round up.
pub(crate) const MOST_PHOTONS: u32 = 4_000_000;
/// Share of the light kept from the previous frame, in modes that show motion.
const KEPT: f32 = 0.5;
/// `GUIDE_WORDS` and `UNGUIDED` in `caustics.wgsl`.
const GUIDE_WORDS: u64 = 1364;
const UNGUIDED: f32 = 0.3;

#[derive(Clone, Copy)]
struct Caster {
    instance: u32,
    glass: bool,
    center: Vec3,
    radius: f32,
}

/// A glowing object, as its part of the emissive triangles.
#[derive(Clone, Copy)]
struct Emitter {
    instance: u32,
    first: u32,
    last: u32,
    cdf: (f32, f32),
    center: Vec3,
    /// Emitted light times area.
    power: f32,
}

#[derive(Clone, Copy)]
enum Source {
    Light(usize),
    Glowing(Emitter),
}

pub(crate) struct Caustics {
    /// The cells, and the guides of the beams. Made when they are first wanted.
    buffers: Option<[wgpu::Buffer; 2]>,
    /// Stands in for them.
    none: wgpu::Buffer,
    beams: TableBuffer,
    casters: Vec<Caster>,
    lights: Vec<GpuLight>,
    emitters: Vec<Emitter>,
    /// Local bounding spheres, by mesh and revision.
    bounds: HashMap<(u64, u64), (Vec3, f32)>,
    /// How many frames of light the cells hold. 0 when they have to be emptied.
    frames: f32,
    /// This frame's photons, and 0 if there is nothing to send them at.
    photons: u32,
}

/// What a frame is seen with.
pub(crate) struct CausticView {
    pub camera: Vec3,
    /// Width of a pixel at a distance of 1.
    pub pixel_angle: f32,
    /// Whether frames are averaged for long enough to need no blur.
    pub refines: bool,
    pub photons: u32,
}

impl Caustics {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            buffers: None,
            none: storage_buffer(device, "vetrace_raytracing no caustics", 16),
            beams: TableBuffer::new(device, "vetrace_raytracing photon beams", 4096),
            casters: Vec::new(),
            lights: Vec::new(),
            emitters: Vec::new(),
            bounds: HashMap::new(),
            frames: 0.0,
            photons: 0,
        }
    }

    pub fn cells(&self) -> &wgpu::Buffer { self.buffers.as_ref().map_or(&self.none, |[cells, _]| cells) }
    pub fn guides(&self) -> &wgpu::Buffer { self.buffers.as_ref().map_or(&self.none, |[_, guides]| guides) }
    pub fn beams(&self) -> &wgpu::Buffer { &self.beams.buffer }
    pub fn active(&self) -> bool { self.photons > 0 }
    pub fn photons(&self) -> u32 { self.photons }
    pub fn photon_groups(&self) -> u32 { self.photons.div_ceil(GROUP) }
    pub fn cell_groups(&self) -> u32 { CELLS.div_ceil(64) as u32 }

    /// Marks the objects that focus light. The largest win if there are too many.
    pub fn find_casters(&mut self, objects: &mut [SceneObject], enabled: bool) {
        self.casters.clear();
        if !enabled { return; }
        if self.bounds.len() > 4096 { self.bounds.clear(); }
        for (index, object) in objects.iter().enumerate() {
            if !focuses_light(&object.instance) { continue; }
            let key = (object.geometry.key, object.geometry.revision);
            let (center, radius) = *self.bounds.entry(key).or_insert_with(|| bounding_sphere(object));
            let scale = object.object_to_world.to_scale_rotation_translation().0.abs().max_element();
            let center = object.object_to_world.transform_point3(center);
            let glass = object.instance.flags & FLAG_GLASS != 0;
            self.casters.push(Caster { instance: index as u32, glass, center, radius: radius * scale });
        }
        self.casters.sort_by(|a, b| b.radius.total_cmp(&a.radius));
        self.casters.truncate(MAX_CASTERS);
        for caster in &self.casters { objects[caster.instance as usize].instance.flags |= FLAG_CAUSTIC; }
    }

    /// Takes over what gives light in a changed scene.
    pub fn set_lights(&mut self, lights: Vec<GpuLight>, emissive: &EmissiveList) {
        self.lights = lights;
        self.emitters.clear();
        let mut before = 0.0;
        for (index, triangle) in (0_u32..).zip(&emissive.triangles) {
            let (e1, e2) = (Vec3::from(triangle.e1), Vec3::from(triangle.e2));
            // Triangles are picked in proportion to their power.
            let power = triangle.cdf - before;
            let center = Vec3::from(triangle.v0) + (e1 + e2) / 3.0;
            match self.emitters.last_mut().filter(|emitter| emitter.instance == triangle.instance) {
                Some(emitter) => {
                    (emitter.last, emitter.cdf.1) = (index, triangle.cdf);
                    emitter.center += center * power;
                    emitter.power += power;
                }
                None => self.emitters.push(Emitter {
                    instance: triangle.instance,
                    first: index,
                    last: index,
                    cdf: (before, triangle.cdf),
                    center: center * power,
                    power,
                }),
            }
            before = triangle.cdf;
        }
        for emitter in &mut self.emitters {
            emitter.center /= emitter.power.max(1.0e-9);
            emitter.power *= emissive.power;
        }
    }

    /// Shares the photons out among the beams. Returns whether a buffer was replaced.
    pub fn plan(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, view: &CausticView, globals: &mut GpuGlobals) -> bool {
        // By square root, so that strong lights don't take them all.
        let mut wanted: Vec<(f32, Caster, Source)> = Vec::new();
        for caster in &self.casters {
            let nearness = 1.0 / (1.0 + caster.center.distance(view.camera) / 10.0);
            let lights = self.lights.iter().enumerate().map(|(index, light)| (Source::Light(index), power_at(light, caster)));
            // Paths find the light that glowing objects send off mirrors.
            let emitters = self
                .emitters
                .iter()
                .filter(|emitter| caster.glass && emitter.instance != caster.instance)
                .map(|emitter| (Source::Glowing(*emitter), emitter.power * 0.5 * cone(caster, emitter.center)));
            for (source, power) in lights.chain(emitters) {
                if power > 1.0e-4 { wanted.push((power.sqrt() * nearness, *caster, source)); }
            }
        }
        wanted.sort_by(|a, b| b.0.total_cmp(&a.0));
        wanted.truncate(MAX_BEAMS);
        // Each keeps its place from frame to frame, and with it its guide.
        wanted.sort_by_key(|(_, caster, source)| match source {
            Source::Light(index) => (caster.instance, 0, *index as u32),
            Source::Glowing(emitter) => (caster.instance, 1, emitter.instance),
        });
        self.photons = 0;
        if wanted.is_empty() {
            self.frames = 0.0;
            return false;
        }

        let total: f32 = wanted.iter().map(|(weight, ..)| weight).sum();
        // Enough that several fall into each cell, unless frames add up.
        let (per_cell, pixels) = if view.refines { (1.0, 1.0) } else { (16.0, 2.0) };
        let mut largest_cell = 0.0_f32;
        let beams: Vec<GpuBeam> = wanted
            .iter()
            .map(|&(weight, caster, source)| {
                let share = (view.photons as f32 * weight / total / GROUP as f32).round().max(1.0) as u32 * GROUP;
                let first_photon = self.photons;
                self.photons += share;
                largest_cell = largest_cell.max(caster.radius * (std::f32::consts::PI * per_cell / (share as f32 * UNGUIDED)).sqrt());
                let (light, emitter) = match source {
                    Source::Light(index) => (index as u32, None),
                    Source::Glowing(emitter) => (GLOWING, Some(emitter)),
                };
                GpuBeam {
                    center: caster.center.to_array(),
                    radius: caster.radius,
                    light,
                    instance: caster.instance,
                    first_photon,
                    photons: share,
                    first_triangle: emitter.map_or(0, |emitter| emitter.first),
                    last_triangle: emitter.map_or(0, |emitter| emitter.last),
                    cdf_from: emitter.map_or(0.0, |emitter| emitter.cdf.0),
                    cdf_to: emitter.map_or(0.0, |emitter| emitter.cdf.1),
                }
            })
            .collect();

        let kept = if view.refines || self.frames == 0.0 { 0.0 } else { KEPT };
        self.frames = self.frames * kept + 1.0;
        globals.beam_count = beams.len() as u32;
        globals.caustic_cell_angle = view.pixel_angle * pixels;
        globals.caustic_cell_size = largest_cell;
        globals.photons_per_cell = per_cell;
        globals.caustic_kept = kept;
        globals.caustic_scale = 1.0 / self.frames;

        let created = self.buffers.is_none();
        self.buffers.get_or_insert_with(|| [
            storage_buffer(device, "vetrace_raytracing caustics", CELLS * 16),
            storage_buffer(device, "vetrace_raytracing photon guides", MAX_BEAMS as u64 * GUIDE_WORDS * 8),
        ]);
        self.beams.write(device, queue, &beams) | created
    }

    /// Frees the cells once they are switched off. Returns whether there were any.
    pub fn stop(&mut self) -> bool {
        (self.photons, self.frames) = (0, 0.0);
        self.buffers.take().is_some()
    }
}

/// Solid glass that light bends in, and polished metal.
fn focuses_light(instance: &GpuInstance) -> bool {
    let has = |flag| instance.flags & flag != 0;
    if has(FLAG_BILLBOARD) || has(FLAG_ALPHA_BLEND) || has(FLAG_ALPHA_MASK) { return false; }
    if has(FLAG_GLASS) { return !has(FLAG_THIN); }
    instance.metallic > 0.5 && instance.roughness < 0.2
}

fn bounding_sphere(object: &SceneObject) -> (Vec3, f32) {
    let points = || object.geometry.vertices().iter().map(|vertex| Vec3::from(vertex.position));
    let low = points().fold(Vec3::MAX, Vec3::min);
    let high = points().fold(Vec3::MIN, Vec3::max);
    let center = (low + high) * 0.5;
    (center, points().map(|point| point.distance(center)).fold(0.0, f32::max))
}

/// Light that falls onto an object's bounding sphere.
fn power_at(light: &GpuLight, caster: &Caster) -> f32 {
    use std::f32::consts::PI;
    // It passes through everything, so nothing can focus it.
    if light.casts_shadows == 0 { return 0.0; }
    let strength: f32 = light.radiance.iter().sum();
    let area = PI * caster.radius * caster.radius;
    if light.kind == LIGHT_DIRECTIONAL { return strength * area; }
    let to_center = caster.center - Vec3::from(light.position);
    let distance = to_center.length();
    if light.range > 0.0 && distance > light.range + caster.radius { return 0.0; }
    if light.kind == LIGHT_SPOT && distance > caster.radius {
        let half_size = (caster.radius / distance).asin();
        let angle = (to_center / distance).dot(Vec3::from(light.direction)).clamp(-1.0, 1.0).acos();
        if angle > light.cos_outer.clamp(-1.0, 1.0).acos() + half_size { return 0.0; }
    }
    strength * cone(caster, Vec3::from(light.position))
}

/// Solid angle that an object's bounding sphere fills, seen from a point.
fn cone(caster: &Caster, from: Vec3) -> f32 {
    let sine = caster.radius / caster.center.distance(from).max(1.0e-6);
    let cosine = if sine >= 1.0 { -1.0 } else { (1.0 - sine * sine).sqrt() };
    2.0 * std::f32::consts::PI * (1.0 - cosine)
}
