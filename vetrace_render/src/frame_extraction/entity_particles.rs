use super::*;
use crate::components::{camera_rotation, BatchForm};

/// The object that draws all of an entity's `ParticleBatch`, or `None` while
/// nothing in it is visible.
pub(super) fn particle_object(
    engine: &Engine,
    entity: Entity,
    batch: &ParticleBatch,
    mut material: Material,
    assets: Option<&RenderAssets>,
    camera: &Camera,
) -> Option<RenderObject> {
    let camera_rotation = camera_rotation(camera)?;
    let (low, high) = extent(batch.particles());
    if low.x > high.x { return None; }

    let world = engine.raw_world();
    let meshes = batch.form == BatchForm::Meshes;
    let mut uv_inset = Vec2::ZERO;
    if !meshes {
        material.base_color_texture = material.base_color_texture.or(batch.fallback_texture);
        // They face the camera, but light and mirrors see them from behind too.
        material.double_sided = true;
        uv_inset = style_sprite(&mut material, assets);
    }

    let mesh = meshes.then(|| own_mesh(world, entity)).flatten();
    let shape = match meshes {
        true => world.get::<Shape>(entity).cloned(),
        false => Some(Shape { primitive: PrimitiveShape::Quad, size: Vec3::ONE }),
    };

    let mut geometry_revision = 0x6261_7463_68_u64;
    reflection_hash_mix(&mut geometry_revision, batch.revision());
    if let Some(asset) = mesh.and_then(|mesh| assets?.meshes.get(&mesh.0)) {
        reflection_hash_mix(&mut geometry_revision, asset.revision);
    }
    // Pictures turn with the camera, and blending needs an order.
    if !meshes || material.alpha_mode.blends() {
        reflection_hash_vec3(&mut geometry_revision, camera.position);
        for value in camera_rotation.to_array() { reflection_hash_mix(&mut geometry_revision, value.to_bits() as u64); }
    }

    Some(RenderObject {
        entity,
        name: world.get::<Name>(entity).map(|name| name.0.clone()),
        transform: GlobalTransform { translation: (low + high) * 0.5, ..GlobalTransform::default() },
        shape,
        mesh,
        material,
        custom_shader: world.get::<CustomShaderMaterial>(entity).cloned(),
        outline: None,
        skin: None,
        sprite: None,
        particle_batch: Some(RenderParticleBatch {
            form: batch.form,
            particles: batch.shared_particles(),
            trails: batch.shared_trails(),
            sheet: batch.sheet.map(|count| count.max(1)),
            uv_inset,
            soft_edges: if meshes { 0.0 } else { batch.soft_edges },
            ray_traced: batch.ray_traced,
            camera_position: camera.position,
            camera_rotation,
        }),
        geometry_revision,
        render_layers: world.get::<RenderLayers>(entity).map_or(ALL_RENDER_LAYERS, |layers| layers.mask),
        baked_lightmap: None,
        baked_probes: None,
    })
}

/// The corners of a box around the centers of all visible particles.
fn extent(particles: &[BatchedParticle]) -> (Vec3, Vec3) {
    let include = |(low, high): (Vec3, Vec3), particle: &BatchedParticle| match particle.is_visible() {
        true => (low.min(particle.position), high.max(particle.position)),
        false => (low, high),
    };
    let nothing = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    #[cfg(feature = "wgpu_render")]
    {
        use rayon::prelude::*;
        let parts = particles.par_chunks(8192).map(|part| part.iter().fold(nothing, include));
        return parts.reduce(|| nothing, |a, b| (a.0.min(b.0), a.1.max(b.1)));
    }
    #[cfg(not(feature = "wgpu_render"))]
    particles.iter().fold(nothing, include)
}

/// The mesh that an entity is drawn with.
pub(super) fn own_mesh(world: &vetrace_core::World, entity: Entity) -> Option<MeshHandle> {
    world
        .get::<Renderable>(entity)
        .and_then(|renderable| renderable.mesh)
        .or_else(|| world.get::<ObjMesh>(entity).map(|mesh| mesh.mesh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::TextureHandle;
    use glam::Vec4;

    fn batch(particles: &[BatchedParticle]) -> ParticleBatch {
        let mut batch = ParticleBatch::default();
        batch.fallback_texture = Some(TextureHandle(9));
        batch.edit().0.extend_from_slice(particles);
        batch
    }

    fn dot(position: Vec3) -> BatchedParticle {
        BatchedParticle { position, size: 1.0, color: Vec4::ONE, ..BatchedParticle::HIDDEN }
    }

    #[test]
    fn a_batch_is_one_object_next_to_the_entity_s_own_shape() {
        let mut engine = Engine::new();
        let actor = engine.spawn_actor("torch").with(Transform::default()).with(Renderable { visible: true, ..Renderable::default() }).build();
        actor.insert(&mut engine, batch(&[dot(Vec3::ZERO), BatchedParticle::HIDDEN, dot(Vec3::X * 4.0)])).unwrap();
        let frame = build_render_frame(&engine);
        assert_eq!(frame.objects.len(), 1, "and no cube that stands in for a missing mesh");
        let object = &frame.objects[0];
        assert_eq!(object.transform.translation, Vec3::X * 2.0);
        assert_eq!(object.material.base_color_texture, Some(TextureHandle(9)));
        assert_eq!(object.material.alpha_mode, AlphaMode::Blend);

        actor.insert(&mut engine, Shape { primitive: PrimitiveShape::Cube, size: Vec3::ONE }).unwrap();
        let frame = build_render_frame(&engine);
        assert_eq!(frame.objects.len(), 2);
        assert_ne!(frame.objects[0].cache_id(), frame.objects[1].cache_id());

        actor.insert(&mut engine, batch(&[BatchedParticle::HIDDEN])).unwrap();
        assert!(build_render_frame(&engine).objects.iter().all(|object| object.particle_batch.is_none()));
    }

    #[test]
    fn mesh_particles_replace_the_entity_s_own_shape_and_keep_its_material() {
        let mut engine = Engine::new();
        let cube = Shape { primitive: PrimitiveShape::Cube, size: Vec3::splat(0.2) };
        let mut debris = batch(&[dot(Vec3::ZERO)]);
        debris.form = BatchForm::Meshes;
        engine.spawn_actor("debris").with(Transform::default()).with(cube.clone()).with(debris).build();
        let frame = build_render_frame(&engine);
        assert_eq!(frame.objects.len(), 1);
        let object = &frame.objects[0];
        assert_eq!(object.shape.as_ref().map(|shape| shape.size), Some(cube.size));
        assert_eq!((object.material.alpha_mode, object.material.base_color_texture), (AlphaMode::Opaque, None));
    }

    #[test]
    fn particles_leave_reflections_alone_and_their_light_follows_their_color() {
        let mut engine = Engine::new();
        engine.spawn_actor("probe").with(Transform::default()).with(ReflectionProbe { capture_mode: ReflectionProbeCaptureMode::Realtime, ..ReflectionProbe::default() }).build();
        let fire = Material { emissive: Vec3::splat(4.0), ..Material::default() };
        let actor = engine.spawn_actor("fire").with(Transform::default()).with(fire).with(EmissiveLightEmitter::default()).build();
        let mut seen = |color: Vec4| {
            actor.insert(&mut engine, batch(&[BatchedParticle { color, ..dot(Vec3::ZERO) }])).unwrap();
            let frame = build_render_frame(&engine);
            (frame.point_lights.first().map(|light| light.color * light.intensity), frame.reflection_global_signature, frame.reflection_layer_signatures)
        };
        let (bright, faint) = (seen(Vec4::new(1.0, 0.5, 0.0, 1.0)), seen(Vec4::new(1.0, 0.5, 0.0, 0.25)));
        assert!(bright.0.unwrap().abs_diff_eq(Vec3::new(4.0, 2.0, 0.0), 1.0e-4));
        assert!(faint.0.unwrap().abs_diff_eq(Vec3::new(1.0, 0.5, 0.0), 1.0e-4));
        assert_eq!((bright.1, bright.2), (faint.1, faint.2));
        assert_eq!(seen(Vec4::ZERO).0, None, "no particles, no light");
    }
}
