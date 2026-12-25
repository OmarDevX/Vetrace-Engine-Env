use super::*;

pub(super) fn extract_entity_renderables(
    engine: &Engine,
    entity: Entity,
    transform: GlobalTransform,
    assets: Option<&RenderAssets>,
    baked_lighting: Option<&BakedLightingScene>,
    scene: &mut SceneExtraction,
) {
    let renderable_visible = engine
        .raw_world()
        .get::<Renderable>(entity)
        .map(|renderable| renderable.visible)
        .unwrap_or(true);
    if !renderable_visible {
        return;
    }

    // Most entities are joints and other bare transforms: leave them before
    // looking up and copying a material.
    let world = engine.raw_world();
    if !(world.has::<Renderable>(entity)
        || world.has::<Shape>(entity)
        || world.has::<ObjMesh>(entity)
        || world.has::<Sprite3D>(entity)
        || world.has::<ParticleBatch>(entity)
        || world.has::<ScreenSpaceRect>(entity)
        || world.has::<EmissiveLightEmitter>(entity))
    {
        return;
    }

    let material = material_for(engine, entity, assets);
    let particle_batch = engine.raw_world().get::<ParticleBatch>(entity);
    if let Some(emitter) = engine.raw_world().get::<EmissiveLightEmitter>(entity) {
        let mut glow = material.emissive;
        if let Some(batch) = particle_batch { glow *= batch.average_color(); }
        push_emissive_point_lights(emitter, glow, &transform, &mut scene.point_lights);
    }
    if let Some(batch) = particle_batch {
        scene.objects.extend(particle_object(engine, entity, batch, material.clone(), assets, &scene.camera));
    }

    if extract_overlay(engine, entity, &material, scene) {
        return;
    }
    extract_sprite(engine, entity, &transform, &material, scene);
    extract_render_object(
        engine,
        entity,
        transform,
        material,
        assets,
        baked_lighting,
        scene,
    );
}

/// Skeletons already posed this frame: the parts of one character name the same
/// joints and sit at the same place, so their matrices and signature are one.
#[cfg(feature = "gltf_animation")]
pub(super) type SkinCache =
    std::collections::HashMap<(Entity, usize, [u32; 10]), (Entity, RenderSkin, u64)>;
#[cfg(not(feature = "gltf_animation"))]
pub(super) type SkinCache = ();

#[cfg(feature = "gltf_animation")]
fn shared_skin(
    engine: &Engine,
    entity: Entity,
    transform: &GlobalTransform,
    skins: &mut SkinCache,
) -> (Option<RenderSkin>, u64) {
    let world = engine.raw_world();
    let Some(skin) = world.get::<vetrace_animation::Skin>(entity) else { return (None, 0); };
    let Some(&first) = skin.joints.first() else { return (None, 0); };
    let mut place = [0; 10];
    let values = transform.translation.to_array().into_iter()
        .chain(transform.rotation.to_array())
        .chain(transform.scale.to_array());
    for (slot, value) in place.iter_mut().zip(values) {
        *slot = value.to_bits();
    }
    let key = (first, skin.joints.len(), place);
    if let Some((owner, posed, signature)) = skins.get(&key) {
        let same = world.get::<vetrace_animation::Skin>(*owner).is_some_and(|other| {
            other.joints == skin.joints && other.inverse_bind_matrices == skin.inverse_bind_matrices
        });
        if same {
            return (Some(posed.clone()), *signature);
        }
    }
    let posed = {
        profile_scope!("frame.skeleton");
        render_skin_for(engine, entity, transform)
    };
    let Some(posed) = posed else { return (None, 0); };
    let signature = {
        profile_scope!("frame.skeleton_hash");
        posed.signature()
    };
    skins.insert(key, (entity, posed.clone(), signature));
    (Some(posed), signature)
}

#[cfg(not(feature = "gltf_animation"))]
fn shared_skin(
    engine: &Engine,
    entity: Entity,
    transform: &GlobalTransform,
    _skins: &mut SkinCache,
) -> (Option<RenderSkin>, u64) {
    let skin = render_skin_for(engine, entity, transform);
    let signature = skin.as_ref().map_or(0, RenderSkin::signature);
    (skin, signature)
}

fn extract_overlay(
    engine: &Engine,
    entity: Entity,
    material: &Material,
    scene: &mut SceneExtraction,
) -> bool {
    let Some(overlay) = engine.raw_world().get::<ScreenSpaceRect>(entity) else {
        return false;
    };

    #[cfg(feature = "egui_render")]
    let draw_overlay_rect = !engine.raw_world().has::<vetrace_ui::UIScreenSpace>(entity);
    #[cfg(not(feature = "egui_render"))]
    let draw_overlay_rect = true;

    if draw_overlay_rect {
        let name = engine
            .raw_world()
            .get::<Name>(entity)
            .map(|name| name.0.clone());
        scene.overlays.push(RenderOverlayRect {
            entity,
            name,
            rect: overlay.clone(),
            material: material.clone(),
        });
    }
    true
}

fn extract_sprite(
    engine: &Engine,
    entity: Entity,
    transform: &GlobalTransform,
    material: &Material,
    scene: &mut SceneExtraction,
) {
    if let Some(sprite) = engine.raw_world().get::<Sprite3D>(entity) {
        scene.sprites.push(RenderSprite {
            entity,
            transform: transform.clone(),
            sprite: sprite.clone(),
            material: material.clone(),
        });
    }
}

fn extract_render_object(
    engine: &Engine,
    entity: Entity,
    transform: GlobalTransform,
    material: Material,
    assets: Option<&RenderAssets>,
    baked_lighting: Option<&BakedLightingScene>,
    scene: &mut SceneExtraction,
) {
    let shape = engine.raw_world().get::<Shape>(entity).cloned();
    let renderable = engine.raw_world().get::<Renderable>(entity);
    let mesh = own_mesh(engine.raw_world(), entity);
    // One entity draws one object: a shape or mesh goes before the sprite.
    let sprite = engine.raw_world().get::<Sprite3D>(entity).filter(|_| shape.is_none() && mesh.is_none());
    let particles = engine.raw_world().get::<ParticleBatch>(entity);
    // They are what its mesh is for.
    if particles.is_some_and(|batch| batch.form == BatchForm::Meshes) { return; }
    // Without either, a `Renderable` draws a cube, unless it is there for particles.
    let stand_in = renderable.is_some() && particles.is_none();
    if !stand_in && shape.is_none() && mesh.is_none() && sprite.is_none() {
        return;
    }

    let name = engine
        .raw_world()
        .get::<Name>(entity)
        .map(|name| name.0.clone());
    let custom_shader = engine
        .raw_world()
        .get::<CustomShaderMaterial>(entity)
        .cloned();
    let outline = engine.raw_world().get::<Outline>(entity).cloned();
    let (skin, mut geometry_revision) = shared_skin(engine, entity, &transform, &mut scene.skins);
    let (transform, shape, material, sprite) = match sprite {
        Some(sprite) => {
            let Some(object) = sprite_object(sprite, &transform, material, assets, &scene.camera) else { return; };
            geometry_revision = object.geometry_revision;
            (object.transform, Some(object.shape), object.material, Some(object.quad))
        }
        None => (transform, shape, material, None),
    };
    if let Some(mesh_asset) = mesh.and_then(|handle| assets.and_then(|assets| assets.meshes.get(&handle.0))) {
        geometry_revision ^= mesh_asset.revision.rotate_left(17);
    }
    let render_layers = engine
        .raw_world()
        .get::<RenderLayers>(entity)
        .map(|layers| layers.mask)
        .unwrap_or(ALL_RENDER_LAYERS);
    let wants_lightmap = engine
        .raw_world()
        .get::<BakedLightmapReceiver>(entity)
        .map(|receiver| receiver.enabled)
        .unwrap_or(false);
    let wants_probes = engine
        .raw_world()
        .get::<BakedLightProbeReceiver>(entity)
        .filter(|receiver| receiver.enabled)
        .map(|receiver| receiver.intensity.max(0.0));

    let mut object = RenderObject {
        entity,
        name,
        transform,
        shape,
        mesh,
        material,
        custom_shader,
        outline,
        skin,
        sprite,
        particle_batch: None,
        geometry_revision,
        render_layers,
        baked_lightmap: None,
        baked_probes: None,
    };
    profile_scope!("frame.baked_lighting");
    let (baked_lightmap, baked_probes) = render_baked_lighting_for_object(
        baked_lighting,
        &object,
        assets,
        wants_lightmap,
        wants_probes,
    );
    object.baked_lightmap = baked_lightmap;
    object.baked_probes = baked_probes;
    scene.objects.push(object);
}
