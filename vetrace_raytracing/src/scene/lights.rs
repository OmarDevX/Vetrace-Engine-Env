use glam::{Mat4, Vec3};
use vetrace_render::{RenderFrame, ShadowMode};

use super::gpu_types::*;
use super::objects::triangle_count;
use super::SceneObject;

/// Emitters past this many triangles are still visible and still light the
/// scene, but only when a bounced path happens to hit them.
const MAX_EMISSIVE_TRIANGLES: usize = 16_384;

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

/// Emissive triangles in world space, picked in proportion to emitted power.
#[derive(Default)]
pub(crate) struct EmissiveList {
    pub triangles: Vec<GpuEmissiveTriangle>,
    /// Sum of emitted light times area.
    pub power: f32,
}

impl EmissiveList {
    /// Also writes each emitter's `light_pdf` into its instance.
    pub(crate) fn build(objects: &mut [SceneObject]) -> Self {
        let mut triangles: Vec<GpuEmissiveTriangle> = Vec::new();
        let mut listed = Vec::new();
        let mut total = 0.0_f64;
        let mut brightest: Vec<(usize, f32)> = Vec::new();
        for (index, object) in objects.iter_mut().enumerate() {
            object.instance.light_pdf = 0.0;
            let power = luminance(object.instance.emissive);
            if power > 0.0 { brightest.push((index, power)); }
        }
        // Real lights first. Many materials carry a faint glow that is not
        // worth aiming shadow rays at.
        brightest.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (index, power) in brightest {
            let object = &objects[index];
            if triangles.len() + triangle_count(&object.geometry) > MAX_EMISSIVE_TRIANGLES {
                continue;
            }
            push_triangles(&mut triangles, index as u32, object, &mut total, power);
            listed.push(index);
        }
        if total <= 0.0 { return Self::default(); }
        for triangle in &mut triangles { triangle.cdf = (triangle.cdf as f64 / total) as f32; }
        if let Some(last) = triangles.last_mut() { last.cdf = 1.0; }
        for index in listed {
            let instance = &mut objects[index].instance;
            instance.light_pdf = (luminance(instance.emissive) as f64 / total) as f32;
        }
        Self { triangles, power: total as f32 }
    }
}

fn push_triangles(
    triangles: &mut Vec<GpuEmissiveTriangle>,
    instance: u32,
    object: &SceneObject,
    total: &mut f64,
    power: f32,
) {
    let vertices = object.geometry.vertices();
    let world = |index: u32, matrix: &Mat4| matrix.transform_point3(Vec3::from(vertices[index as usize].position));
    for primitive in 0..triangle_count(&object.geometry) as u32 {
        let corner = |offset: u32| match object.geometry.indices() {
            Some(indices) => indices[(primitive * 3 + offset) as usize],
            None => primitive * 3 + offset,
        };
        let v0 = world(corner(0), &object.object_to_world);
        let e1 = world(corner(1), &object.object_to_world) - v0;
        let e2 = world(corner(2), &object.object_to_world) - v0;
        let area = 0.5 * e1.cross(e2).length();
        if !(area > 0.0 && area.is_finite()) { continue; }
        *total += (area * power) as f64;
        triangles.push(GpuEmissiveTriangle {
            v0: v0.to_array(),
            instance,
            e1: e1.to_array(),
            primitive,
            e2: e2.to_array(),
            cdf: *total as f32,
        });
    }
}
