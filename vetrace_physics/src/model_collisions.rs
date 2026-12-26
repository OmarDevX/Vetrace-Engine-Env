//! Gives `Model`s the colliders that their `collision` asks for.

use std::collections::HashSet;

use glam::{Quat, Vec3};
use rapier3d::na::Point3;
use rapier3d::parry::shape::TriMeshFlags;
use rapier3d::prelude::{ColliderBuilder, SharedShape};
use vetrace_core::{Engine, Entity, GlobalTransform, Parent, Transform};
use vetrace_render::{GltfImportedCollider, MeshAsset, Model, ModelCollision, ModelPart, RenderAssets, Renderable};

use crate::colliders::{vec3_bits, ColliderSignature};
use crate::components::{CharacterBody3D, KinematicBody, RigidBody3D, StaticBody};
use crate::state::{isometry_from_pose, PhysicsPose, PhysicsState};
use crate::sync::{combine_global, current_global_transform, sync_collider_handle};

/// Mesh, its revision, and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ShapeKey {
    mesh: u64,
    revision: u64,
    collision: ModelCollision,
    scale: [u32; 3],
}

#[derive(Clone)]
pub(crate) struct ModelShape {
    shape: SharedShape,
    center: Vec3,
}

/// A part of a model, and the collider it needs.
pub(crate) struct Part {
    pub entity: Entity,
    model: Entity,
    body: Entity,
    key: ShapeKey,
    /// None if the physics state has it.
    shape: Option<ModelShape>,
    /// Where it is on the body.
    pose: PhysicsPose,
}

/// Finds the parts that need colliders. Models without a body become static ones.
pub(crate) fn collect(engine: &mut Engine) -> Vec<Part> {
    let world = engine.raw_world();
    let models: Vec<(Entity, ModelCollision)> = world
        .query::<Model>()
        .into_iter()
        .filter(|(_, model)| model.collision != ModelCollision::None)
        .map(|(entity, model)| (entity, model.collision))
        .collect();
    if models.is_empty() { return Vec::new(); }

    // A file that names its own colliders knows better.
    let named: HashSet<Entity> = world
        .query::<GltfImportedCollider>()
        .into_iter()
        .filter(|(_, collider)| !collider.sensor)
        .filter_map(|(entity, _)| world.get::<ModelPart>(entity).map(|part| part.0))
        .collect();
    let bodies: std::collections::HashMap<Entity, (Entity, ModelCollision)> = models
        .into_iter()
        .filter(|(model, _)| !named.contains(model))
        .map(|(model, collision)| (model, (body_of(engine, model), collision)))
        // Characters have their capsule.
        .filter(|(_, (body, _))| !engine.raw_world().has::<CharacterBody3D>(*body))
        .collect();
    for (model, (body, _)) in &bodies {
        if model == body && !has_body(engine, *model) { engine.raw_world_mut().insert(*model, StaticBody::default()); }
    }

    let world = engine.raw_world();
    let known = engine.get_resource::<PhysicsState>().map(|state| &state.model_shapes);
    let Some(assets) = engine.get_resource::<RenderAssets>() else { return Vec::new(); };
    let mut built = std::collections::HashMap::new();
    let mut parts = Vec::new();
    for (entity, ModelPart(model)) in world.query::<ModelPart>() {
        let Some(&(body, collision)) = bodies.get(model) else { continue; };
        let Some(handle) = world.get::<Renderable>(entity).and_then(|part| part.mesh) else { continue; };
        let Some(mesh) = assets.meshes.get(&handle.0) else { continue; };
        // Bones move the triangles of a character elsewhere.
        if mesh.vertices.first().is_none_or(|vertex| vertex.weights != [0.0; 4]) { continue; }

        let dynamic = world.get::<RigidBody3D>(body).is_some_and(|body| body.dynamic);
        let collision = if dynamic && collision == ModelCollision::Exact { ModelCollision::Convex } else { collision };
        let on_body = transform_on(engine, entity, body);
        let key = ShapeKey { mesh: handle.0, revision: mesh.revision, collision, scale: vec3_bits(on_body.scale) };
        let shape = if known.is_some_and(|known| known.contains_key(&key)) {
            None
        } else {
            Some(built.entry(key).or_insert_with(|| build(mesh, collision, on_body.scale)).clone())
        };
        let pose = PhysicsPose { translation: on_body.translation, rotation: on_body.rotation };
        parts.push(Part { entity, model: *model, body, key, shape, pose });
    }
    parts
}

fn has_body(engine: &Engine, entity: Entity) -> bool {
    let world = engine.raw_world();
    world.has::<RigidBody3D>(entity) || world.has::<StaticBody>(entity) || world.has::<KinematicBody>(entity)
}

/// The body that carries a model: its own, that of something it is attached to, or a
/// new one of its own.
fn body_of(engine: &Engine, model: Entity) -> Entity {
    let mut entity = model;
    // As deep as any sensible hierarchy.
    for _ in 0..64 {
        if has_body(engine, entity) { return entity; }
        match engine.raw_world().get::<Parent>(entity) {
            Some(parent) => entity = parent.0,
            None => break,
        }
    }
    model
}

/// Where `entity` is on `body`, with its size in the world. This doesn't change as the
/// body moves.
fn transform_on(engine: &Engine, entity: Entity, body: Entity) -> GlobalTransform {
    let world = engine.raw_world();
    let scale = current_global_transform(engine, body, &mut Vec::new()).scale;
    let mut chain = Vec::new();
    let mut at = entity;
    while at != body {
        chain.push(world.get::<Transform>(at).cloned().unwrap_or_default());
        let Some(parent) = world.get::<Parent>(at) else { break; };
        at = parent.0;
    }
    let start = GlobalTransform { translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale };
    chain.iter().rev().fold(start, |parent, local| combine_global(&parent, local))
}

fn build(mesh: &MeshAsset, collision: ModelCollision, scale: Vec3) -> ModelShape {
    let points: Vec<Vec3> = mesh.vertices.iter().map(|vertex| vertex.position * scale).collect();
    let corners = || points.iter().map(|point| Point3::new(point.x, point.y, point.z));
    let exact = || {
        // `FIX_INTERNAL_EDGES` keeps things from catching on the edges between the
        // triangles of a floor, but lets them through a triangle from behind. So there
        // are triangles for both sides. It joins equal corners, which would cancel the
        // two sides out, so those of the second one are the least bit off.
        let count = points.len() as u32;
        let back = corners().map(|corner| Point3::new(corner.x.next_up(), corner.y, corner.z));
        let triangles = mesh.indices.chunks_exact(3).flat_map(|t| [[t[0], t[1], t[2]], [t[0] + count, t[2] + count, t[1] + count]]);
        SharedShape::trimesh_with_flags(corners().chain(back).collect(), triangles.collect(), TriMeshFlags::FIX_INTERNAL_EDGES).ok()
    };
    let shape = match collision {
        ModelCollision::Exact => exact(),
        ModelCollision::Convex => SharedShape::convex_hull(&corners().collect::<Vec<_>>()),
        _ => None,
    };
    if let Some(shape) = shape { return ModelShape { shape, center: Vec3::ZERO }; }

    let low = points.iter().copied().fold(Vec3::INFINITY, Vec3::min);
    let high = points.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
    let half = ((high - low) * 0.5).max(Vec3::splat(0.005));
    ModelShape { shape: SharedShape::cuboid(half.x, half.y, half.z), center: (low + high) * 0.5 }
}

pub(crate) fn sync(state: &mut PhysicsState, parts: Vec<Part>) {
    let used: HashSet<ShapeKey> = parts.iter().map(|part| part.key).collect();
    state.model_shapes.retain(|key, _| used.contains(key));
    for part in parts {
        let Some(body) = state.entity_bodies.get(&part.body).copied() else { continue; };
        if let Some(shape) = part.shape { state.model_shapes.entry(part.key).or_insert(shape); }
        let Some(ModelShape { shape, center }) = state.model_shapes.get(&part.key).cloned() else { continue; };
        let pose = isometry_from_pose(PhysicsPose { translation: part.pose.translation + part.pose.rotation * center, ..part.pose });

        let moved_on = state.entity_colliders.get(&part.entity).and_then(|handle| state.colliders.get(*handle));
        if moved_on.is_some_and(|collider| collider.parent() != Some(body)) { state.collider_cache.remove(&part.entity); }
        let builder = || Some(ColliderBuilder::new(shape).position(pose).friction(0.7));
        let Some(handle) = sync_collider_handle(state, part.entity, body, ColliderSignature::Model(part.key), builder) else { continue; };
        // Whatever hits a part has hit the model.
        state.collider_entities.insert(handle, part.model);
        // Asking for it mutably counts as a change, which costs time.
        if state.colliders.get(handle).and_then(|collider| collider.position_wrt_parent()) == Some(&pose) { continue; }
        if let Some(collider) = state.colliders.get_mut(handle) { collider.set_position_wrt_parent(pose); }
    }
}

#[cfg(test)]
mod tests {
    use vetrace_core::Actor;
    use vetrace_core::Plugin as _;
    use vetrace_render::MeshVertex;

    use super::*;
    use crate::{raycast_colliders, Collider, ColliderShape, RapierPhysicsPlugin, Velocity};

    struct World {
        engine: Engine,
        physics: RapierPhysicsPlugin,
    }

    impl World {
        fn new() -> Self {
            let mut engine = Engine::new();
            engine.insert_resource(RenderAssets::default());
            let mut physics = RapierPhysicsPlugin::new();
            physics.initialize(&mut engine).unwrap();
            Self { engine, physics }
        }

        fn run(&mut self, steps: usize) {
            for _ in 0..steps { self.physics.update(&mut self.engine, 1.0 / 60.0).unwrap(); }
        }

        /// A model of one part, which is `lift` above its origin.
        fn model(&mut self, collision: ModelCollision, corners: &[Vec3], indices: Vec<u32>, place: Transform, lift: f32) -> Actor {
            let vertices = corners.iter().map(|corner| MeshVertex { position: *corner, ..MeshVertex::default() }).collect();
            let mesh = MeshAsset { name: "mesh".into(), vertices, indices, revision: 0 };
            let mesh = self.engine.get_resource_mut::<RenderAssets>().unwrap().insert_mesh(mesh);
            let model = self.engine.spawn_actor("model").with(place).with(Model { path: String::new(), collision }).build();
            let part = self.engine
                .spawn_actor("part")
                .with(Transform { translation: Vec3::Y * lift, ..Transform::default() })
                .with(Renderable { mesh: Some(mesh), material: None, visible: true })
                .with(ModelPart(model.entity()))
                .build();
            part.set_parent(&mut self.engine, model).unwrap();
            model
        }

        fn ball(&mut self, at: Vec3) -> Actor {
            let collider = Collider { shape: ColliderShape::Sphere, half_extents: Vec3::splat(0.5), ..Collider::default() };
            let place = Transform { translation: at, ..Transform::default() };
            self.engine.spawn_actor("ball").with(place).with(RigidBody3D::default()).with(collider).with(Velocity::default()).build()
        }

        fn at(&self, actor: Actor) -> Vec3 { actor.get_component::<Transform>(&self.engine).unwrap().translation }
    }

    /// A floor of 1 m squares around the origin, seen from above.
    fn floor(size: u32) -> (Vec<Vec3>, Vec<u32>) {
        let at = |x: u32, z: u32| Vec3::new(x as f32 - size as f32 * 0.5, 0.0, z as f32 - size as f32 * 0.5);
        let corners = (0..=size).flat_map(|x| (0..=size).map(move |z| at(x, z))).collect();
        let index = |x: u32, z: u32| x * (size + 1) + z;
        let squares = (0..size).flat_map(|x| (0..size).map(move |z| (x, z)));
        let indices = squares.flat_map(|(x, z)| {
            [index(x, z), index(x, z + 1), index(x + 1, z + 1), index(x, z), index(x + 1, z + 1), index(x + 1, z)]
        });
        (corners, indices.collect())
    }

    #[test]
    fn things_stand_on_levels_and_fall_past_models_without_collision() {
        let (corners, indices) = floor(8);
        for (collision, lands) in [(ModelCollision::Exact, true), (ModelCollision::None, false)] {
            let mut world = World::new();
            // Twice as large, so its part is 2 m above its origin.
            let place = Transform { translation: Vec3::new(5.0, 1.0, 0.0), scale: Vec3::splat(2.0), ..Transform::default() };
            let level = world.model(collision, &corners, indices.clone(), place, 1.0);
            let ball = world.ball(Vec3::new(11.0, 5.0, 3.0));
            world.run(180);
            assert_eq!((world.at(ball).y - 3.5).abs() < 0.05, lands, "{collision:?}: {}", world.at(ball));

            let hit = raycast_colliders(&world.engine, Vec3::new(1.0, 9.0, 1.0), Vec3::NEG_Y, 50.0, |_| true);
            assert_eq!(hit.is_some_and(|hit| hit.entity == Some(level.entity()) && (hit.distance - 6.0).abs() < 0.01), lands);
        }
    }

    #[test]
    fn walking_over_the_seams_of_a_floor_is_smooth() {
        let (corners, indices) = floor(40);
        let mut world = World::new();
        world.model(ModelCollision::Exact, &corners, indices, Transform::default(), 0.0);
        let place = Transform { translation: Vec3::new(-15.0, 0.9, -11.3), ..Transform::default() };
        let hero = world.engine.spawn_actor("hero").with(place).with(CharacterBody3D::capsule(0.4, 1.8)).build();
        world.run(30);
        let start = world.at(hero);
        let mut highest = f32::MIN;
        let mut lowest = f32::MAX;
        for _ in 0..300 {
            hero.get_component_mut::<CharacterBody3D>(&mut world.engine).unwrap().desired_velocity = Vec3::new(4.0, 0.0, 1.7);
            world.run(1);
            highest = highest.max(world.at(hero).y);
            lowest = lowest.min(world.at(hero).y);
        }
        let way = world.at(hero) - start;
        assert!(way.x > 19.0 && way.z > 8.0, "walked {way}");
        assert!(lowest > 0.85 && highest < 0.95, "height {lowest}..{highest}");
    }

    #[test]
    fn crates_slide_over_the_seams_of_a_floor() {
        let (corners, indices) = floor(24);
        let slide = |collision| {
            let mut world = World::new();
            world.model(collision, &corners, indices.clone(), Transform::default(), 0.0);
            let place = Transform { translation: Vec3::new(-10.0, 0.51, -5.3), ..Transform::default() };
            let collider = Collider { shape: ColliderShape::Cube, half_extents: Vec3::splat(0.5), ..Collider::default() };
            let speed = Velocity { linear: Vec3::new(10.0, 0.0, 3.0), ..Velocity::default() };
            let sliding = world.engine.spawn_actor("crate").with(place).with(RigidBody3D::default()).with(collider).with(speed).build();
            world.run(120);
            world.at(sliding)
        };
        let (flat, triangles) = (slide(ModelCollision::Box), slide(ModelCollision::Exact));
        assert!(flat.x > -4.0 && flat.distance(triangles) < 0.05, "{flat} on a box, {triangles} on triangles");
    }

    #[test]
    fn single_sided_walls_stop_things_from_both_sides() {
        // A wall that faces +X.
        let corners = [Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 5.0, -5.0), Vec3::new(0.0, 5.0, 5.0), Vec3::new(0.0, 0.0, 5.0)];
        let (ground, indices) = floor(12);
        for side in [1.0, -1.0] {
            let mut world = World::new();
            world.model(ModelCollision::Exact, &ground, indices.clone(), Transform::default(), 0.0);
            world.model(ModelCollision::Exact, &corners, vec![0, 1, 2, 0, 2, 3], Transform::default(), 0.0);
            let place = Transform { translation: Vec3::new(3.0 * side, 0.9, 0.3), ..Transform::default() };
            let hero = world.engine.spawn_actor("hero").with(place).with(CharacterBody3D::capsule(0.4, 1.8)).build();
            for _ in 0..120 {
                hero.get_component_mut::<CharacterBody3D>(&mut world.engine).unwrap().desired_velocity = Vec3::X * -4.0 * side;
                world.run(1);
            }
            assert!((world.at(hero).x * side - 0.4).abs() < 0.05, "from side {side}: {}", world.at(hero));
        }
    }

    #[test]
    fn models_that_can_move_fall_and_carry_their_parts() {
        let cube: Vec<Vec3> = (0..8).map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32) - 0.5).collect();
        for collision in [ModelCollision::Exact, ModelCollision::Convex, ModelCollision::Box] {
            let mut world = World::new();
            let (corners, indices) = floor(8);
            world.model(ModelCollision::Exact, &corners, indices, Transform::default(), 0.0);
            let place = Transform { translation: Vec3::Y * 4.0, ..Transform::default() };
            let crate_model = world.model(collision, &cube, vec![0, 1, 2], place, 0.5);
            crate_model.insert(&mut world.engine, RigidBody3D::default()).unwrap();
            world.run(240);
            assert!(world.at(crate_model).y.abs() < 0.05, "{collision:?}: {}", world.at(crate_model));
        }
    }

    #[test]
    fn levels_can_move_and_change_size() {
        let (corners, indices) = floor(8);
        let mut world = World::new();
        let level = world.model(ModelCollision::Exact, &corners, indices, Transform::default(), 1.0);
        let height = |world: &World| raycast_colliders(&world.engine, Vec3::new(3.3, 50.0, 3.4), Vec3::NEG_Y, 99.0, |_| true).map(|hit| hit.position.y);
        for (translation, scale, expected) in [(0.0, 1.0, Some(1.0)), (2.0, 1.0, Some(3.0)), (2.0, 3.0, Some(5.0)), (2.0, 0.5, None)] {
            let place = Transform { translation: Vec3::Y * translation, scale: Vec3::splat(scale), ..Transform::default() };
            level.insert(&mut world.engine, place).unwrap();
            world.run(2);
            match (height(&world), expected) {
                (Some(height), Some(expected)) => assert!((height - expected).abs() < 0.001, "{height} instead of {expected}"),
                (height, expected) => assert_eq!(height, expected),
            }
        }
    }

    #[test]
    fn copies_share_their_shape() {
        let (corners, indices) = floor(4);
        let mut world = World::new();
        let first = world.model(ModelCollision::Exact, &corners, indices, Transform::default(), 0.0);
        let part = first.children(&world.engine)[0].get_component::<Renderable>(&world.engine).unwrap().clone();
        for x in 1..20 {
            let place = Transform { translation: Vec3::X * 10.0 * x as f32, ..Transform::default() };
            let model = world.engine.spawn_actor("model").with(place).with(Model { path: String::new(), collision: ModelCollision::Exact }).build();
            let copy = world.engine.spawn_actor("part").with(Transform::default()).with(part.clone()).with(ModelPart(model.entity())).build();
            copy.set_parent(&mut world.engine, model).unwrap();
        }
        world.run(2);
        let state = world.engine.get_resource::<PhysicsState>().unwrap();
        assert_eq!((state.colliders.len(), state.model_shapes.len()), (20, 1));

        first.get_component_mut::<Model>(&mut world.engine).unwrap().collision = ModelCollision::None;
        world.run(1);
        assert_eq!(world.engine.get_resource::<PhysicsState>().unwrap().colliders.len(), 19);
    }
}
