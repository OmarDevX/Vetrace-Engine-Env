use std::collections::HashMap;

use glam::Vec3;
use rapier3d::na as nalgebra;
use rapier3d::prelude::{point, vector, CoefficientCombineRule, QueryFilter, Ray};
use vetrace_core::components::builtins::Transform;
use vetrace_core::engine::Engine;
use vetrace_core::Entity;

use crate::components::{
    AngularVelocity, CharacterBody3D, CharacterController3D, CharacterControllerState, Collider,
    ColliderShape, RigidBody3D, Velocity,
};
use crate::state::{isometry_from_pose, PhysicsPose, PhysicsState};

pub(crate) fn prepare_character_bodies(engine: &mut Engine) {
    let bodies: Vec<_> = engine.raw_world().query::<CharacterBody3D>()
        .into_iter()
        .map(|(entity, body)| (entity, body.clone()))
        .collect();

    for (entity, body) in bodies {
        if !engine.raw_world().has::<Transform>(entity) {
            engine.raw_world_mut().insert(entity, Transform::default());
        }
        if !engine.raw_world().has::<RigidBody3D>(entity) {
            engine.raw_world_mut().insert(entity, RigidBody3D::default());
        }
        if !engine.raw_world().has::<Velocity>(entity) {
            engine.raw_world_mut().insert(entity, Velocity::default());
        }
        if !engine.raw_world().has::<AngularVelocity>(entity) {
            engine.raw_world_mut().insert(entity, AngularVelocity::default());
        }
        if !engine.raw_world().has::<Collider>(entity) {
            engine.raw_world_mut().insert(entity, Collider {
                handle: None,
                shape: ColliderShape::Capsule,
                half_extents: Vec3::new(body.radius, body.height * 0.5, body.radius),
                offset: Vec3::ZERO,
                ..Collider::default()
            });
        }
        if !engine.raw_world().has::<CharacterController3D>(entity) {
            engine.raw_world_mut().insert(entity, body.sensor());
        } else if let Some(sensor) = engine.raw_world_mut().get_mut::<CharacterController3D>(entity) {
            *sensor = body.sensor();
        }
        if !engine.raw_world().has::<CharacterControllerState>(entity) {
            engine.raw_world_mut().insert(entity, CharacterControllerState::default());
        }
    }
}

/// Sets the velocities of the characters, and returns those that walk on the ground
/// with the vertical speed that this takes.
pub(crate) fn apply_character_body_motion(engine: &mut Engine, dt: f32) -> HashMap<Entity, f32> {
    let bodies: Vec<_> = engine.raw_world().query::<CharacterBody3D>()
        .into_iter()
        .map(|(entity, body)| {
            let state = engine.raw_world().get::<CharacterControllerState>(entity).cloned().unwrap_or_default();
            (entity, body.clone(), state)
        })
        .collect();

    let mut walking = HashMap::new();
    for (entity, body, state) in bodies {
        let mut desired = body.desired_velocity;
        desired.y = 0.0;
        desired = desired.clamp_length_max(body.move_speed.max(0.0));

        if state.grounded && state.ground_normal.y > 0.05 {
            desired = (desired - state.ground_normal * desired.dot(state.ground_normal))
                .clamp_length_max(body.move_speed.max(0.0));
        }

        // Gravity alone would let it float down stairs and slopes.
        let gap = state.ground_distance - body.height * 0.5 - body.radius * (1.0 / state.ground_normal.y.max(0.05) - 1.0);
        let physics = engine.get_resource::<PhysicsState>();
        let floats = state.grounded && gap > 0.0 && !physics.is_some_and(|physics| stands_on_something(physics, entity));
        let fall = if floats { (gap / dt.max(1.0 / 240.0)).min(body.move_speed) } else { 0.0 };

        if let Some(velocity) = engine.raw_world_mut().get_mut::<Velocity>(entity) {
            velocity.linear.x = desired.x;
            velocity.linear.z = desired.z;

            // Such as by an impulse.
            let launched = velocity.linear.y > state.vertical_speed + 0.01;
            if body.jump_requested && state.grounded {
                velocity.linear.y = body.jump_speed;
            } else if body.stop_on_ground && state.grounded && !launched {
                velocity.linear.y = desired.y - fall;
                walking.insert(entity, desired.y);
            } else if velocity.linear.y < -body.max_fall_speed {
                velocity.linear.y = -body.max_fall_speed;
            }
        }

        if let Some(existing) = engine.raw_world_mut().get_mut::<CharacterBody3D>(entity) {
            existing.jump_requested = false;
        }
    }
    walking
}

/// Characters choose their own speed, so what else slows, turns or pulls them gets in
/// the way: they would trip over edges, stick to walls and slip down slopes.
pub(crate) fn sync_character_bodies(engine: &mut Engine, walking: &HashMap<Entity, f32>) {
    // Those that stopped being characters, such as ragdolls, keep their controller.
    let controllers: Vec<_> = engine.raw_world().query::<CharacterController3D>()
        .into_iter()
        .map(|(entity, _)| (entity, engine.raw_world().has::<CharacterBody3D>(entity), engine.raw_world().get::<Collider>(entity).map_or(0.0, |collider| collider.friction)))
        .collect();
    let Some(physics) = engine.get_resource_mut::<PhysicsState>() else { return; };
    for (entity, character, friction) in controllers {
        if let Some(body) = physics.entity_bodies.get(&entity).and_then(|handle| physics.bodies.get_mut(*handle)) {
            if body.is_rotation_locked() != [character; 3] { body.lock_rotations(character, true); }
            let gravity = if walking.contains_key(&entity) { 0.0 } else { 1.0 };
            if body.gravity_scale() != gravity { body.set_gravity_scale(gravity, true); }
        }
        if let Some(collider) = physics.entity_colliders.get(&entity).and_then(|handle| physics.colliders.get_mut(*handle)) {
            let (friction, rule) = if character { (0.0, CoefficientCombineRule::Min) } else { (friction, CoefficientCombineRule::Average) };
            collider.set_friction(friction);
            collider.set_friction_combine_rule(rule);
        }
    }
}

fn stands_on_something(physics: &PhysicsState, entity: Entity) -> bool {
    let Some(&own) = physics.entity_colliders.get(&entity) else { return false; };
    physics.narrow_phase.contact_pairs_with(own).any(|pair| {
        pair.manifolds.iter().any(|manifold| {
            let up = if pair.collider1 == own { -manifold.data.normal.y } else { manifold.data.normal.y };
            up > 0.05 && manifold.points.iter().any(|point| point.dist < 0.01)
        })
    })
}

/// Climbing a step lifts a walking character, but must not throw it up.
pub(crate) fn keep_walking_characters_down(engine: &mut Engine, walking: &HashMap<Entity, f32>) {
    for (entity, speed) in walking {
        if let Some(velocity) = engine.raw_world_mut().get_mut::<Velocity>(*entity) {
            velocity.linear.y = velocity.linear.y.min(speed.max(0.0));
        }
    }
}

pub(crate) fn update_character_controller_states(engine: &mut Engine, walking: &HashMap<Entity, f32>) {
    let controllers: Vec<_> = engine.raw_world().query::<CharacterController3D>()
        .into_iter()
        .map(|(entity, controller)| {
            let transform = engine.raw_world().get::<Transform>(entity).cloned().unwrap_or_default();
            let vertical_speed = engine.raw_world().get::<Velocity>(entity).map(|v| v.linear.y).unwrap_or(0.0);
            (entity, controller.clone(), transform, vertical_speed)
        })
        .collect();

    let states: Vec<_> = engine
        .get_resource::<PhysicsState>()
        .map(|state| {
            controllers
                .iter()
                .map(|(entity, controller, transform, vertical_speed)| {
                    let ray_origin = transform.translation;
                    let walks = walking.contains_key(entity);
                    let reach = if walks { controller.ground_snap.max(controller.step_height) } else { controller.ground_snap };
                    let max_distance = controller.height * 0.5 + reach + 0.08;
                    let ray = Ray::new(point![ray_origin.x, ray_origin.y, ray_origin.z], vector![0.0, -1.0, 0.0]);
                    let mut filter = QueryFilter::default();
                    filter.exclude_rigid_body = state.entity_bodies.get(entity).copied();
                    let hit = state.query_pipeline.cast_ray_and_get_normal(
                        &state.bodies,
                        &state.colliders,
                        &ray,
                        max_distance,
                        true,
                        filter,
                    );
                    let mut out = CharacterControllerState { vertical_speed: *vertical_speed, ..CharacterControllerState::default() };
                    if let Some((collider, intersection)) = hit {
                        let raw_normal = Vec3::new(intersection.normal.x, intersection.normal.y, intersection.normal.z);
                        let normal = if raw_normal.length_squared() > 1.0e-8 { raw_normal.normalize() } else { Vec3::Y };
                        let slope = normal.angle_between(Vec3::Y);
                        out.ground_entity = state.collider_entities.get(&collider).copied();
                        out.ground_distance = intersection.time_of_impact;
                        out.ground_normal = normal;
                        out.slope_radians = slope;
                        out.grounded = out.ground_entity != Some(*entity)
                            && intersection.time_of_impact <= max_distance
                            && slope <= controller.max_slope_radians
                            && (walks || (-0.75..=0.25).contains(vertical_speed));
                    }
                    (*entity, out)
                })
                .collect()
        })
        .unwrap_or_default();

    for (entity, state) in states {
        if engine.raw_world().has::<CharacterControllerState>(entity) {
            if let Some(existing) = engine.raw_world_mut().get_mut::<CharacterControllerState>(entity) {
                *existing = state;
            }
        } else {
            engine.raw_world_mut().insert(entity, state);
        }
    }
}

/// Corrects small character-controller penetration after Rapier has solved the
/// frame. Rapier still performs the actual collision response; this helper only
/// keeps the ECS/rigid-body center aligned with the controller capsule when a
/// grounded character is microscopically below the walkable surface.
pub(crate) fn snap_character_bodies_to_ground(engine: &mut Engine) {
    let snap_ops: Vec<_> = engine.raw_world().query::<CharacterBody3D>()
        .into_iter()
        .filter_map(|(entity, body)| {
            if !body.snap_to_ground { return None; }
            let controller = body.sensor();
            let state = engine.raw_world().get::<CharacterControllerState>(entity)?;
            if !state.grounded || !state.ground_distance.is_finite() {
                return None;
            }

            // The ray starts at the character body center. For the simplified
            // FPS capsule used by the active backend, the expected distance from
            // center to walkable ground is half the controller height.
            let expected_distance = controller.height * 0.5;
            let correction_y = expected_distance - state.ground_distance;

            // Only raise characters out of penetration, and do it in small
            // increments.  The old cap used ground_snap + step_height, which can
            // allow a visible 30-50cm pop if Rapier lets the capsule sink for a
            // frame during jump/landing.  A tiny correction keeps the controller
            // stable without camera/mesh teleporting upward.
            let max_correction = 0.025_f32;
            if correction_y > 0.0005 {
                Some((entity, correction_y.min(max_correction)))
            } else {
                None
            }
        })
        .collect();

    if snap_ops.is_empty() {
        return;
    }

    let mut body_updates = Vec::new();
    for (entity, correction_y) in snap_ops {
        let mut new_pose = None;
        if let Some(transform) = engine.raw_world_mut().get_mut::<Transform>(entity) {
            transform.translation.y += correction_y;
            new_pose = Some(PhysicsPose::from_transform(transform));
        }

        if let Some(velocity) = engine.raw_world_mut().get_mut::<Velocity>(entity) {
            if velocity.linear.y < 0.0 {
                velocity.linear.y = 0.0;
            }
        }

        if let Some(pose) = new_pose {
            body_updates.push((entity, pose));
        }
    }

    if body_updates.is_empty() {
        return;
    }

    if let Some(physics) = engine.get_resource_mut::<PhysicsState>() {
        for (entity, pose) in body_updates {
            if let Some(handle) = physics.entity_bodies.get(&entity).copied() {
                if let Some(body) = physics.bodies.get_mut(handle) {
                    body.set_position(isometry_from_pose(pose), true);
                    physics.transform_cache.insert(entity, pose);
                    let mut linvel = *body.linvel();
                    if linvel.y < 0.0 {
                        linvel.y = 0.0;
                        body.set_linvel(linvel, true);
                    }
                }
            }
        }
        physics.query_pipeline.update(&physics.colliders);
    }
}

#[cfg(test)]
mod tests {
    use glam::Quat;
    use vetrace_core::{Actor, Plugin as _};

    use super::*;
    use crate::{RapierPhysicsPlugin, StaticBody};

    struct World {
        engine: Engine,
        physics: RapierPhysicsPlugin,
        hero: Actor,
    }

    impl World {
        fn new(at: Vec3) -> Self {
            let mut engine = Engine::new();
            let mut physics = RapierPhysicsPlugin::new();
            physics.initialize(&mut engine).unwrap();
            let place = Transform { translation: at, ..Transform::default() };
            let hero = engine.spawn_actor("hero").with(place).with(CharacterBody3D::capsule(0.4, 1.8)).build();
            let mut world = Self { engine, physics, hero };
            world.block(Vec3::NEG_Y * 0.5, Vec3::new(50.0, 0.5, 50.0), 0.0);
            world
        }

        /// A static box, tilted around Z.
        fn block(&mut self, center: Vec3, half: Vec3, tilt: f32) {
            let place = Transform { translation: center, rotation: Quat::from_rotation_z(tilt), ..Transform::default() };
            let collider = Collider { shape: ColliderShape::Cube, half_extents: half, ..Collider::default() };
            self.engine.spawn_actor("block").with(place).with(StaticBody::default()).with(collider).build();
        }

        /// Walks along X, and returns the place after each step.
        fn walk(&mut self, speed: f32, steps: usize) -> Vec<Vec3> {
            (0..steps)
                .map(|_| {
                    self.hero.get_component_mut::<CharacterBody3D>(&mut self.engine).unwrap().desired_velocity = Vec3::X * speed;
                    self.physics.update(&mut self.engine, 1.0 / 60.0).unwrap();
                    self.hero.get_component::<Transform>(&self.engine).unwrap().translation
                })
                .collect()
        }

        fn grounded(&self) -> bool { self.hero.get_component::<CharacterControllerState>(&self.engine).unwrap().grounded }
    }

    #[test]
    fn characters_stay_on_the_ground_after_stairs() {
        for speed in [1.0, 4.0] {
            let mut world = World::new(Vec3::new(-1.0, 0.9, 0.0));
            for step in 0..5 {
                let height = 0.2 * (step + 1) as f32;
                world.block(Vec3::new(5.0 + 0.4 * step as f32, height * 0.5, 0.0), Vec3::new(5.0, height * 0.5, 2.0), 0.0);
            }
            let up = world.walk(speed, (6.0 / speed * 60.0) as usize);
            let highest = up.iter().map(|at| at.y).fold(f32::MIN, f32::max);
            let last = up.last().unwrap();
            assert!(last.x > 2.0 && (last.y - 1.9).abs() < 0.01 && highest < 1.92, "{speed} m/s: got to {last}, at most {highest} high");

            let down = world.walk(-speed, (6.0 / speed * 60.0) as usize);
            for at in &down {
                // The step below the center, or the one that the edge of the capsule is still on.
                let ground = |x: f32| ((x / 0.4 + 1.0).floor() * 0.2).clamp(0.0, 1.0);
                assert!(at.y < ground(at.x + 0.4) + 0.92, "{speed} m/s: floats at {at}");
            }
            assert!((down.last().unwrap().y - 0.9).abs() < 0.01, "{speed} m/s: got down to {}", down.last().unwrap());
        }
    }

    #[test]
    fn characters_follow_slopes_and_can_jump_on_them() {
        // Up and down 25 degrees, with 10 m on each side.
        let tilt = 25.0_f32.to_radians();
        let mut world = World::new(Vec3::new(-12.0, 0.9, 0.0));
        let top = 10.0 * tilt.tan();
        let half = Vec3::new(5.0 / tilt.cos(), 0.5, 2.0);
        for side in [-1.0, 1.0] {
            let normal = Vec3::new(side * tilt.sin(), tilt.cos(), 0.0);
            world.block(Vec3::new(side * 5.0, top * 0.5, 0.0) - normal * 0.5, half, -side * tilt);
        }
        // What the center of a capsule on the slope is above it.
        let above = 0.5 + 0.4 / tilt.cos();
        let mut grounded = 0;
        for _ in 0..400 {
            let at = world.walk(4.0, 1)[0];
            if at.x.abs() < 9.0 && at.x.abs() > 1.0 {
                let height = at.y - (top - at.x.abs() * tilt.tan());
                assert!((height - above).abs() < 0.05, "{height} above the slope at {at}, instead of {above}");
                assert!(world.grounded(), "in the air at {at}");
                grounded += 1;
            }
            if at.x > 9.0 { break; }
        }
        assert!(grounded > 200, "{grounded}");

        world.hero.get_component_mut::<Transform>(&mut world.engine).unwrap().translation = Vec3::new(-5.0, top * 0.5 + above, 0.0);
        world.walk(4.0, 20);
        let start = world.walk(4.0, 1)[0];
        world.hero.get_component_mut::<CharacterBody3D>(&mut world.engine).unwrap().jump_requested = true;
        let highest = world.walk(0.0, 40).iter().map(|at| at.y).fold(f32::MIN, f32::max);
        assert!(highest > start.y + 0.8, "jumped from {} to {highest}", start.y);
        let landed = world.walk(0.0, 60)[59];
        assert!(world.grounded());
        // Standing doesn't slip.
        assert!(world.walk(0.0, 60)[59].distance(landed) < 0.01);
    }

    #[test]
    fn scripts_can_launch_characters() {
        let mut world = World::new(Vec3::Y * 0.9);
        world.walk(4.0, 10);
        world.hero.get_component_mut::<Velocity>(&mut world.engine).unwrap().linear.y = 10.0;
        let highest = world.walk(4.0, 60).iter().map(|at| at.y).fold(f32::MIN, f32::max);
        assert!((highest - 5.9).abs() < 0.3, "{highest}");
        assert!((world.walk(4.0, 90)[89].y - 0.9).abs() < 0.01);
    }
}
