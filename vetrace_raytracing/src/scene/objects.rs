use glam::{Mat4, Vec3};
use vetrace_core::Entity;
use vetrace_render::extension::SceneGeometry;
use vetrace_render::{
    AlphaMode, CustomShaderReflectionCaptureMode, CustomShaderRenderBucket, Material, PrimitiveShape, RenderFrame,
    RenderObject,
};

use super::gpu_types::*;
use super::TextureTable;
use crate::path_tracer::SceneResources;
use crate::RaytracingMode;

/// TLAS mask bit for objects the tracer draws itself. The engine rasterizes the
/// others on top. Bounces see all of them, custom shaders through their
/// standard material.
const MASK_DRAWN: u8 = 0x1;
/// TLAS mask bit that every object has, since bounces look for any bit.
const MASK_BOUNCES: u8 = 0x2;
/// TLAS mask bit for objects that stop light.
const MASK_SHADOWS: u8 = 0x4;

/// One object ready to become a TLAS instance.
pub(crate) struct SceneObject {
    pub entity: Entity,
    pub geometry: SceneGeometry,
    pub object_to_world: Mat4,
    pub mask: u8,
    /// Hits need the shader's alpha or glass test.
    pub non_opaque: bool,
    pub dynamic: bool,
    /// Its shadows and light vary all the time, but never by much.
    pub flickers: bool,
    pub instance: GpuInstance,
}

pub(crate) fn collect_objects(
    resources: &mut impl SceneResources,
    frame: &RenderFrame,
    mode: RaytracingMode,
    textures: &mut TextureTable,
) -> Vec<SceneObject> {
    let mut objects = Vec::with_capacity(frame.objects.len());
    for object in &frame.objects {
        let Some(mask) = instance_mask(object, mode) else { continue; };
        let object_to_world = object_matrix(object);
        if !object_to_world.is_finite() { continue; }
        let Some(geometry) = resources.geometry(object) else { continue; };
        if triangle_count(&geometry) == 0 { continue; }
        let mut instance = material_instance(resources, object, textures);
        if object_to_world.determinant() < 0.0 { instance.flags |= FLAG_FLIPPED; }
        objects.push(SceneObject {
            entity: object.entity,
            geometry,
            object_to_world,
            mask,
            non_opaque: instance.flags & (FLAG_ALPHA_MASK | FLAG_ALPHA_BLEND | FLAG_GLASS) != 0,
            dynamic: object.skin.is_some() || object.particle_batch.is_some(),
            flickers: object.has_particle_sprites(),
            instance,
        });
    }
    objects
}

pub(crate) fn triangle_count(geometry: &SceneGeometry) -> usize {
    geometry.indices().map_or(geometry.vertices().len(), <[u32]>::len) / 3
}

/// Whether the engine rasterizes an object over the traced image: particles that
/// are not ray traced, and soft sprites, such as smoke. Rays hit or miss those
/// at random, and that grain only averages out in a picture that stands still.
pub(crate) fn drawn_on_top(object: &RenderObject, mode: RaytracingMode) -> bool {
    is_left_out(object) || mode != RaytracingMode::Reference && is_soft_sprite(object)
}

/// Whether no ray should hit an object at all.
fn is_left_out(object: &RenderObject) -> bool {
    object.particle_batch.as_ref().is_some_and(|batch| !batch.ray_traced)
}

fn is_soft_sprite(object: &RenderObject) -> bool {
    (object.sprite.is_some() || object.has_particle_sprites())
        && object.material.alpha_mode.blends()
        && !object.material.is_glass
}

fn instance_mask(object: &RenderObject, mode: RaytracingMode) -> Option<u8> {
    if is_left_out(object) { return None; }
    let Some(custom) = object.custom_shader.as_ref() else {
        let mut mask = MASK_BOUNCES;
        if !drawn_on_top(object, mode) { mask |= MASK_DRAWN; }
        // Flames give light and do not stand in its way.
        if !(is_soft_sprite(object) && object.material.emissive.max_element() > 0.0) { mask |= MASK_SHADOWS; }
        return Some(mask);
    };
    // Transparent and overlay shells (water, clouds, highlights) would show up
    // as solid blocks in reflections and shadows.
    let solid = matches!(custom.render_bucket, CustomShaderRenderBucket::Opaque)
        && !matches!(custom.reflection_capture_mode, CustomShaderReflectionCaptureMode::Exclude);
    solid.then_some(MASK_BOUNCES | MASK_SHADOWS)
}

fn object_matrix(object: &RenderObject) -> Mat4 {
    // Acceleration structures need invertible transforms, but flattened
    // objects with a zero scale axis are valid in the engine.
    let axis = |v: f32| if v.abs() < 1.0e-5 { 1.0e-5_f32.copysign(v) } else { v };
    let scale = object.transform.scale;
    Mat4::from_scale_rotation_translation(
        Vec3::new(axis(scale.x), axis(scale.y), axis(scale.z)),
        object.transform.rotation,
        object.transform.translation,
    )
}

/// Row-major 3x4 matrix as the TLAS expects it.
pub(crate) fn instance_transform(m: &Mat4) -> [f32; 12] {
    let rows = m.transpose();
    let mut out = [0.0; 12];
    out[..4].copy_from_slice(&rows.x_axis.to_array());
    out[4..8].copy_from_slice(&rows.y_axis.to_array());
    out[8..].copy_from_slice(&rows.z_axis.to_array());
    out
}

fn material_instance(
    resources: &mut impl SceneResources,
    object: &RenderObject,
    textures: &mut TextureTable,
) -> GpuInstance {
    let material = &object.material;
    let uv_scale = material.uv_scale.max(glam::Vec2::splat(0.0001));
    GpuInstance {
        base_color: material.base_color.clamp(Vec3::ZERO, Vec3::ONE).to_array(),
        alpha: material.alpha.clamp(0.0, 1.0),
        emissive: material.emissive.max(Vec3::ZERO).to_array(),
        roughness: material.roughness.clamp(0.0, 1.0),
        uv_scale: uv_scale.to_array(),
        metallic: material.metallic.clamp(0.0, 1.0),
        normal_scale: material.normal_scale.max(0.0),
        // Filled in once the geometry has a place in the shared buffers.
        first_vertex: 0,
        first_index: 0,
        flags: material_flags(object, material),
        alpha_cutoff: material.alpha_cutoff.clamp(0.0, 1.0),
        base_texture: textures.slot(resources, material.base_color_texture, true),
        normal_texture: textures.slot(resources, material.normal_texture, false),
        metallic_roughness_texture: textures.slot(resources, material.metallic_roughness_texture, false),
        emissive_texture: textures.slot(resources, material.emissive_texture, true),
        ior: material.ior.clamp(1.0, 4.0),
        light_pdf: 0.0,
        _pad: [0.0; 2],
    }
}

fn material_flags(object: &RenderObject, material: &Material) -> u32 {
    let mut flags = 0;
    if material.double_sided { flags |= FLAG_DOUBLE_SIDED; }
    if object.particle_batch.is_some() { flags |= FLAG_TINTED_GLOW; }
    if object.has_particle_sprites() { flags |= FLAG_BILLBOARD; }
    if object.sprite.is_some_and(|sprite| sprite.billboard) { flags |= FLAG_BILLBOARD; }
    if material.is_glass {
        flags |= FLAG_GLASS;
        let flat = object.mesh.is_none()
            && object.shape.as_ref().is_some_and(|shape| {
                matches!(shape.primitive, PrimitiveShape::Plane | PrimitiveShape::Quad)
            });
        if flat || material.thin_glass { flags |= FLAG_THIN; }
        return flags;
    }
    // Same rule the raster renderer uses to pick its transparent pipeline.
    match material.alpha_mode {
        AlphaMode::Mask => flags |= FLAG_ALPHA_MASK,
        AlphaMode::Blend | AlphaMode::Additive => flags |= FLAG_ALPHA_BLEND,
        AlphaMode::Opaque if material.alpha < 0.999 => flags |= FLAG_ALPHA_BLEND,
        AlphaMode::Opaque => {}
    }
    flags
}
