use super::*;

pub(super) fn sync_colliders(
    state: &mut PhysicsState,
    colliders: Vec<ColliderEntry>,
    mesh_colliders: Vec<MeshColliderEntry>,
    updates: &mut PhysicsSyncUpdates,
) {
    for (entity, collider, transform) in colliders {
        let Some(body_handle) = state.entity_bodies.get(&entity).copied() else {
            continue;
        };
        let effective_collider = scaled_collider(&collider, transform.scale());
        let signature = ColliderSignature::from_collider(&effective_collider);
        let builder = || {
            let offset = effective_collider.offset;
            Some(collider_builder(&effective_collider).translation(rapier3d::na::Vector3::new(offset.x, offset.y, offset.z)))
        };
        if let Some(handle) = sync_collider_handle(state, entity, body_handle, signature, builder) {
            updates.colliders.push((entity, handle));
        }
    }

    for (entity, collider, transform) in mesh_colliders {
        let Some(body_handle) = state.entity_bodies.get(&entity).copied() else {
            continue;
        };
        let signature = ColliderSignature::from_mesh_collider(&collider, transform.scale());
        let builder = || mesh_collider_builder(&collider, transform.scale());
        if let Some(handle) = sync_collider_handle(state, entity, body_handle, signature, builder) {
            updates.mesh_colliders.push((entity, handle));
        }
    }
}

/// The collider of an entity, which `builder` makes if it has none like it. Building
/// one from a mesh takes long.
pub(crate) fn sync_collider_handle(
    state: &mut PhysicsState,
    entity: Entity,
    body_handle: rapier3d::prelude::RigidBodyHandle,
    signature: ColliderSignature,
    builder: impl FnOnce() -> Option<rapier3d::prelude::ColliderBuilder>,
) -> Option<rapier3d::prelude::ColliderHandle> {
    let cached = state.entity_colliders.get(&entity).copied();
    if cached.is_some() && state.collider_cache.get(&entity) == Some(&signature) { return cached; }

    let collider = builder()?.build();
    if let Some(old) = cached {
        state.entity_colliders.remove(&entity);
        state.collider_entities.remove(&old);
        let _ = state.colliders.remove(old, &mut state.islands, &mut state.bodies, true);
    }
    let handle = state.colliders.insert_with_parent(collider, body_handle, &mut state.bodies);
    state.entity_colliders.insert(entity, handle);
    state.collider_entities.insert(handle, entity);
    state.collider_cache.insert(entity, signature);
    Some(handle)
}
