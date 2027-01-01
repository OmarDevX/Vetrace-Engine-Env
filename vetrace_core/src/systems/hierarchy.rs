use std::any::Any;
use std::error::Error;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::app::Plugin;
use crate::components::builtins::{GlobalTransform, Parent, Transform, TransformDirty};
use crate::ecs::{Entity, World};
use crate::engine::Engine;
use crate::{Actor, Stage};

fn combine(parent: &GlobalTransform, local: &Transform) -> GlobalTransform {
    GlobalTransform {
        translation: parent.translation + parent.rotation * (local.translation * parent.scale),
        rotation: parent.rotation * local.rotation,
        scale: parent.scale * local.scale,
    }
}

fn compute_entity(
    world: &World,
    entity: Entity,
    known: &mut FxHashMap<Entity, GlobalTransform>,
    stack: &mut Vec<Entity>,
) -> GlobalTransform {
    if let Some(global) = known.get(&entity) {
        return global.clone();
    }

    let local = world.get::<Transform>(entity).cloned().unwrap_or_default();
    if stack.contains(&entity) {
        // Cycle guard: keep the entity local rather than recursing forever.
        return GlobalTransform::from(&local);
    }

    stack.push(entity);
    let global = match world.get::<Parent>(entity) {
        Some(parent) => combine(&compute_entity(world, parent.0, known, stack), &local),
        None => GlobalTransform::from(&local),
    };
    stack.pop();
    known.insert(entity, global.clone());
    global
}

/// Rebuilds `GlobalTransform` components from `Transform` + `Parent`.
///
/// This intentionally lives in core because every feature crate can consume the
/// result without depending on each other.
pub fn propagate_global_transforms(engine: &mut Engine) {
    // Repair the derived index in case a low-level subsystem imported Parent
    // components directly.
    engine.rebuild_hierarchy_index();
    let mut dirty_roots = engine.raw_world_mut().take_changed::<Transform>();
    dirty_roots.extend(engine.raw_world_mut().take_changed::<Parent>());
    dirty_roots.extend(
        engine
            .raw_world()
            .query::<TransformDirty>()
            .into_iter()
            .map(|(entity, _)| entity),
    );

    // What moved takes everything below it along.
    let mut affected = FxHashSet::default();
    let mut queue = dirty_roots.clone();
    while let Some(entity) = queue.pop() {
        if !affected.insert(entity) { continue; }
        if let Some(hierarchy) = engine.hierarchy() {
            queue.extend(hierarchy.children_of(Actor::from_entity(entity)).map(Actor::entity));
        }
    }

    let mut known = FxHashMap::default();
    for entity in affected {
        if engine.raw_world().has::<Transform>(entity) {
            let global = compute_entity(engine.raw_world(), entity, &mut known, &mut Vec::new());
            engine.raw_world_mut().insert(entity, global);
        }
    }
    for entity in dirty_roots {
        engine.raw_world_mut().remove::<TransformDirty>(entity);
    }
}

/// Legacy compatibility plugin. `Engine::new` installs transform propagation
/// in the standard schedule automatically.
pub struct HierarchyPlugin;

impl HierarchyPlugin {
    pub fn new() -> Self { Self }
}

impl Default for HierarchyPlugin {
    fn default() -> Self { Self::new() }
}

impl Plugin for HierarchyPlugin {
    fn name(&self) -> &'static str { "core_hierarchy" }
    fn update_stage(&self) -> Stage { Stage::PostUpdate }

    fn initialize(&mut self, _engine: &mut Engine) -> Result<(), Box<dyn Error>> { Ok(()) }

    fn update(&mut self, _engine: &mut Engine, _dt: f32) -> Result<(), Box<dyn Error>> {
        // Engine::new owns the scheduled propagation systems; avoid duplicate work.
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

impl Engine {
    /// Immediately refresh derived world transforms. Most apps can rely on the
    /// built-in post-update system; tools may call this after a batch edit that
    /// needs world-space results in the same function.
    pub fn sync_transforms(&mut self) { propagate_global_transforms(self); }
}
