use std::collections::{HashMap, HashSet};

use glam::{Mat4, Vec3};
use vetrace_render::{RenderFrame, ShadowMode};

use super::gpu_types::*;
use super::objects::{instance_transform, triangle_count};
use super::SceneObject;

/// Meshes of emitters past this many triangles are still visible and still light the
/// scene, but only when a bounced path happens to hit them. Those that deform have as
/// many of their own.
const MAX_EMISSIVE_TRIANGLES: usize = 1 << 18;

/// Lights keep their `ShadowMode`: games place shadowless lights inside lamp
/// meshes, which would otherwise swallow them. `force_shadows` overrides it.
pub(crate) fn collect_lights(frame: &RenderFrame, force_shadows: bool) -> Vec<GpuLight> {
    let mut lights = Vec::new();
    let casts_shadows = |mode: ShadowMode| (force_shadows || mode != ShadowMode::None) as u32;
    let radiance = |color: Vec3, intensity: f32| color.max(Vec3::ZERO) * intensity.max(0.0);
    for light in &frame.directional_lights {
        lights.push(GpuLight {
            kind: LIGHT_DIRECTIONAL,
            radiance: radiance(light.color, light.intensity).to_array(),
            direction: light.direction.try_normalize().unwrap_or(Vec3::NEG_Y).to_array(),
            casts_shadows: casts_shadows(light.shadow_mode),
            ..bytemuck::Zeroable::zeroed()
        });
    }
    // Emissive surfaces are traced directly, so their point-light stand-ins
    // would light the scene twice.
    for light in frame.point_lights.iter().filter(|light| !light.emissive_proxy) {
        lights.push(GpuLight {
            position: light.position.to_array(),
            kind: LIGHT_POINT,
            radiance: radiance(light.color, light.intensity).to_array(),
            range: light.range.unwrap_or(0.0).max(0.0),
            casts_shadows: casts_shadows(light.shadow_mode),
            ..bytemuck::Zeroable::zeroed()
        });
    }
    for light in &frame.spot_lights {
        lights.push(GpuLight {
            position: light.position.to_array(),
            kind: LIGHT_SPOT,
            radiance: radiance(light.color, light.intensity).to_array(),
            range: light.range.unwrap_or(0.0).max(0.0),
            direction: light.direction.try_normalize().unwrap_or(Vec3::NEG_Z).to_array(),
            cos_inner: light.inner_cone_angle.max(0.0).cos(),
            cos_outer: light.outer_cone_angle.max(light.inner_cone_angle + 0.001).cos(),
            casts_shadows: casts_shadows(light.shadow_mode),
            _pad: [0.0; 2],
        });
    }
    lights.retain(|light| light.radiance != [0.0; 3]);
    lights
}

/// The raster renderer adds this light to scenes that have none, so an empty
/// project is not black.
pub(crate) fn fallback_sun() -> GpuLight {
    GpuLight {
        kind: LIGHT_DIRECTIONAL,
        radiance: [1.0; 3],
        direction: vetrace_render::DEFAULT_SUN_DIRECTION.normalize().to_array(),
        casts_shadows: 1,
        ..bytemuck::Zeroable::zeroed()
    }
}

fn luminance(color: [f32; 3]) -> f32 { Vec3::from(color).dot(Vec3::new(0.2126, 0.7152, 0.0722)) }

/// A glowing object.
#[derive(Clone, Copy)]
pub(crate) struct Emitter {
    pub instance: u32,
    pub center: Vec3,
    pub area: f32,
    /// Emitted light times area.
    pub power: f32,
}

/// What glows, for shadow rays to aim at: an object, picked in proportion to the light it
/// sends, then a place on it. Objects with the same mesh share a table of its triangles.
#[derive(Default)]
pub(crate) struct EmissiveList {
    pub emitters: Vec<Emitter>,
    pub table: Vec<GpuEmitter>,
    /// For each triangle, how much of its mesh's area is in it and those before it.
    pub shares: Vec<f32>,
    /// How many of `shares` are of `meshes[0]`.
    still: usize,
    /// Those that stay as they are, and those that deform. Flames have a new mesh with
    /// each frame, which shouldn't have all the others measured again.
    meshes: [HashMap<MeshKey, EmissiveMesh>; 2],
}

/// A mesh, its revision, and the shape that its object gives it.
type MeshKey = (u64, u64, [i32; 6]);

#[derive(Clone, Copy)]
struct EmissiveMesh {
    first: u32,
    triangles: u32,
    /// In the size where `stretch` is 1.
    area: f32,
    /// In the space of the mesh.
    center: Vec3,
}

impl EmissiveList {
    /// Also writes each emitter's `light_pdf` into its instance. Returns from where on
    /// `shares` changed, which moving and turning an object doesn't.
    pub(crate) fn update(&mut self, objects: &mut [SceneObject]) -> Option<usize> {
        let mut glowing: Vec<(usize, f32, MeshKey, f32)> = Vec::new();
        for (index, object) in objects.iter_mut().enumerate() {
            object.instance.light_pdf = 0.0;
            let light = luminance(object.instance.emissive);
            if !(light > 0.0) { continue; }
            let (stretch, shape) = stretch(&object.object_to_world);
            glowing.push((index, light, (object.geometry.key, object.geometry.revision, shape), stretch));
        }
        // Real lights first. Many materials carry a faint glow that is not
        // worth aiming shadow rays at.
        glowing.sort_by(|a, b| b.1.total_cmp(&a.1));

        let mut changed = None;
        for (deforms, meshes) in [false, true].into_iter().zip(&mut self.meshes) {
            let these = || glowing.iter().filter(|(index, ..)| objects[*index].dynamic == deforms);
            let used: HashSet<&MeshKey> = these().map(|(_, _, key, _)| key).collect();
            let same = used.len() == meshes.len() && used.iter().all(|key| meshes.contains_key(*key));
            if !same || changed.is_some() {
                let first = if deforms { self.still } else { 0 };
                changed = changed.or(Some(first));
                self.shares.truncate(first);
                meshes.clear();
                for (index, _, key, stretch) in these() {
                    if meshes.contains_key(key) { continue; }
                    let mesh = add_mesh(&mut self.shares, first + MAX_EMISSIVE_TRIANGLES, &objects[*index], *stretch);
                    meshes.insert(*key, mesh);
                }
            }
            if !deforms && changed.is_some() { self.still = self.shares.len(); }
        }

        self.emitters.clear();
        self.table.clear();
        let mut total = 0.0_f64;
        for (index, light, key, stretch) in &glowing {
            let mesh = self.meshes[usize::from(objects[*index].dynamic)][key];
            let (area, matrix) = (mesh.area * stretch, &objects[*index].object_to_world);
            if !(area > 0.0 && area.is_finite()) { continue; }
            total += (light * area) as f64;
            self.emitters.push(Emitter {
                instance: *index as u32,
                center: matrix.transform_point3(mesh.center),
                area,
                power: light * area,
            });
            self.table.push(GpuEmitter {
                object_to_world: instance_transform(matrix),
                instance: *index as u32,
                first_share: mesh.first,
                triangles: mesh.triangles,
                cdf: total as f32,
            });
        }
        // The last one's is 1 by this, whatever got lost in rounding.
        for row in &mut self.table { row.cdf /= total as f32; }
        for emitter in &self.emitters {
            let instance = &mut objects[emitter.instance as usize].instance;
            instance.light_pdf = (luminance(instance.emissive) as f64 / total) as f32;
        }
        changed
    }
}

/// How much larger an object makes areas, and the shape that it gives them: the lengths of
/// its axes compared with the longest, and the angles between them.
fn stretch(object_to_world: &Mat4) -> (f32, [i32; 6]) {
    let [x, y, z] = [object_to_world.x_axis, object_to_world.y_axis, object_to_world.z_axis].map(|axis| axis.truncate());
    let longest = x.length().max(y.length()).max(z.length());
    // Coarse enough that turning an object doesn't change it. Lengths by their logarithm,
    // so that thin ones are told apart too.
    let coarse = |value: f32| (value * 4096.0).round() as i32;
    let length = |axis: Vec3| coarse((axis.length() / longest).ln());
    let angle = |a: Vec3, b: Vec3| coarse(a.dot(b) / (a.length() * b.length()));
    (longest * longest, [length(x), length(y), length(z), angle(x, y), angle(y, z), angle(z, x)])
}

/// Adds the triangles of an object to `shares`. Its area is 0 if they would be more than `most`.
fn add_mesh(shares: &mut Vec<f32>, most: usize, object: &SceneObject, stretch: f32) -> EmissiveMesh {
    let first = shares.len();
    let count = triangle_count(&object.geometry);
    let mut mesh = EmissiveMesh { first: first as u32, triangles: count as u32, area: 0.0, center: Vec3::ZERO };
    if first + count > most { return mesh; }
    let vertices = object.geometry.vertices();
    let mut total = 0.0_f64;
    for primitive in 0..count {
        let [a, b, c] = [0, 1, 2].map(|offset| {
            let corner = primitive * 3 + offset;
            let vertex = object.geometry.indices().map_or(corner, |indices| indices[corner] as usize);
            Vec3::from(vertices[vertex].position)
        });
        let edge = |to: Vec3| object.object_to_world.transform_vector3(to - a);
        let area = 0.5 * edge(b).cross(edge(c)).length() / stretch;
        if area > 0.0 && area.is_finite() {
            total += area as f64;
            mesh.center += (a + b + c) / 3.0 * area;
        }
        shares.push(total as f32);
    }
    mesh.area = total as f32;
    mesh.center /= mesh.area.max(f32::MIN_POSITIVE);
    for share in &mut shares[first..] { *share /= mesh.area; }
    mesh
}
