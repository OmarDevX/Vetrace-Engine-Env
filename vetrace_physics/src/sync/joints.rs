use rapier3d::na::{Isometry3, Point3, UnitQuaternion, Vector3};
use rapier3d::prelude::{GenericJointBuilder, ImpulseJointHandle, JointAxesMask, JointAxis, RigidBodyHandle};

use super::*;
use crate::components::{BallJoint, RevoluteJoint};

/// What a joint component asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct JointDef {
    target: Option<Entity>,
    anchor: Vec3,
    /// Of a hinge, with the angles it stays between.
    hinge: Option<(Vec3, Option<[f32; 2]>)>,
}

/// A joint that exists, and between which bodies.
#[derive(Clone, Copy, Debug)]
pub(crate) struct JointEntry {
    def: JointDef,
    bodies: [RigidBodyHandle; 2],
    handle: ImpulseJointHandle,
}

pub(super) fn collect_joints(engine: &Engine) -> Vec<(Entity, JointDef)> {
    let hinges = engine.raw_world().query::<RevoluteJoint>().into_iter().map(|(entity, joint)| {
        (entity, JointDef { target: joint.target, anchor: joint.anchor, hinge: Some((joint.axis, joint.limits)) })
    });
    let balls = engine
        .raw_world()
        .query::<BallJoint>()
        .into_iter()
        .map(|(entity, joint)| (entity, JointDef { target: joint.target, anchor: joint.anchor, hinge: None }));
    hinges.chain(balls).collect()
}

/// Makes the joints whose bodies are there, as things stand when it does.
pub(super) fn sync_joints(state: &mut PhysicsState, joints: Vec<(Entity, JointDef)>) {
    let wanted: FxHashSet<Entity> = joints.iter().map(|(entity, _)| *entity).collect();
    let gone: Vec<Entity> = state.entity_joints.keys().filter(|entity| !wanted.contains(entity)).copied().collect();
    for entity in gone { remove_joint(state, entity); }

    for (entity, def) in joints {
        let body = state.entity_bodies.get(&entity).copied();
        let other = match def.target {
            Some(target) => state.entity_bodies.get(&target).copied(),
            None => Some(world_body(state)),
        };
        let (Some(body), Some(other)) = (body, other) else {
            remove_joint(state, entity);
            continue;
        };
        // Removing a body also removes its joints.
        let kept = state.entity_joints.get(&entity).is_some_and(|entry| {
            entry.def == def && entry.bodies == [other, body] && state.impulse_joints.get(entry.handle).is_some()
        });
        if kept || body == other { continue; }
        remove_joint(state, entity);

        let axes = if def.hinge.is_some() { JointAxesMask::LOCKED_REVOLUTE_AXES } else { JointAxesMask::LOCKED_SPHERICAL_AXES };
        // A hinge turns around the x axis of its frame.
        let axis = def.hinge.map_or(Vec3::X, |(axis, _)| axis.try_normalize().unwrap_or(Vec3::Y));
        let turn = UnitQuaternion::rotation_between(&Vector3::x(), &Vector3::new(axis.x, axis.y, axis.z))
            .unwrap_or_else(|| UnitQuaternion::from_axis_angle(&Vector3::y_axis(), std::f32::consts::PI));
        let frame = Isometry3::from_parts(Point3::new(def.anchor.x, def.anchor.y, def.anchor.z).into(), turn);
        let (Some(at), Some(other_at)) = (state.bodies.get(body), state.bodies.get(other)) else { continue; };
        let other_frame = other_at.position().inverse() * at.position() * frame;
        let mut joint = GenericJointBuilder::new(axes).local_frame1(other_frame).local_frame2(frame).contacts_enabled(false);
        if let Some((_, Some(limits))) = def.hinge { joint = joint.limits(JointAxis::AngX, limits); }
        let handle = state.impulse_joints.insert(other, body, joint, true);
        state.entity_joints.insert(entity, JointEntry { def, bodies: [other, body], handle });
    }
}

fn remove_joint(state: &mut PhysicsState, entity: Entity) {
    if let Some(entry) = state.entity_joints.remove(&entity) { state.impulse_joints.remove(entry.handle, true); }
}

/// What joints without a target hold on to.
fn world_body(state: &mut PhysicsState) -> RigidBodyHandle {
    if let Some(handle) = state.world_body.filter(|handle| state.bodies.get(*handle).is_some()) { return handle; }
    let handle = state.bodies.insert(RigidBodyBuilder::fixed());
    state.world_body = Some(handle);
    handle
}

#[cfg(test)]
mod tests {
    use glam::Quat;
    use vetrace_core::{Actor, Plugin};

    use super::*;
    use crate::components::ColliderShape;
    use crate::{PhysicsActorExt, RapierPhysicsBackend, RapierPhysicsPlugin};
    use vetrace_core::backends::PhysicsBackend;

    fn engine() -> Engine {
        let mut engine = Engine::new();
        RapierPhysicsPlugin::new().initialize(&mut engine).unwrap();
        engine
    }

    fn body(engine: &mut Engine, at: Vec3) -> Actor {
        let collider = Collider { shape: ColliderShape::Cube, half_extents: Vec3::splat(0.1), ..Collider::default() };
        let transform = Transform { translation: at, ..Transform::default() };
        engine.spawn_actor("body").with(transform).with(RigidBody3D::default()).with(collider).build()
    }

    fn run(engine: &mut Engine, steps: usize, mut each: impl FnMut(&Engine)) {
        for _ in 0..steps {
            RapierPhysicsBackend::new().step(engine, 1.0 / 60.0);
            each(engine);
        }
    }

    fn pose(engine: &Engine, actor: Actor) -> Transform { actor.get_component::<Transform>(engine).cloned().unwrap() }

    #[test]
    fn a_pendulum_swings_around_its_anchor() {
        let mut engine = engine();
        let ball = body(&mut engine, Vec3::new(1.0, 2.0, 0.0));
        ball.insert(&mut engine, BallJoint { target: None, anchor: Vec3::new(-1.0, 0.0, 0.0) }).unwrap();
        let mut lowest = f32::MAX;
        run(&mut engine, 120, |engine| {
            let at = pose(engine, ball).translation;
            assert!((at.distance(Vec3::new(0.0, 2.0, 0.0)) - 1.0).abs() < 0.03, "it is at {at}");
            lowest = lowest.min(at.y);
        });
        assert!(lowest < 1.1, "it only got down to {lowest}");

        ball.remove::<BallJoint>(&mut engine).unwrap();
        run(&mut engine, 120, |_| {});
        assert!(pose(&engine, ball).translation.y < -3.0, "it still hangs");
    }

    #[test]
    fn a_door_turns_on_its_hinge_as_far_as_it_may() {
        let mut engine = engine();
        let door = body(&mut engine, Vec3::new(0.5, 1.0, 0.0));
        let hinge = RevoluteJoint { anchor: Vec3::new(-0.5, 0.0, 0.0), limits: Some([-1.0, 1.0]), ..RevoluteJoint::default() };
        door.insert(&mut engine, hinge).unwrap();
        run(&mut engine, 1, |_| {});
        door.set_velocity(&mut engine, Vec3::new(0.0, 0.0, 6.0)).unwrap();
        let mut widest = 0.0_f32;
        run(&mut engine, 90, |engine| {
            let now = pose(engine, door);
            assert!((now.translation.y - 1.0).abs() < 0.03, "it sinks to {}", now.translation.y);
            widest = widest.max(now.rotation.angle_between(Quat::IDENTITY));
        });
        assert!((0.8..1.15).contains(&widest), "it opened by {widest}");
    }

    #[test]
    fn links_hold_on_to_each_other() {
        let mut engine = engine();
        let mut above = None;
        let links: Vec<Actor> = (0..4)
            .map(|i| {
                let link = body(&mut engine, Vec3::new(0.0, 5.0 - i as f32 * 0.5, 0.0));
                link.insert(&mut engine, BallJoint { target: above, anchor: Vec3::new(0.0, 0.25, 0.0) }).unwrap();
                above = Some(link.entity());
                link
            })
            .collect();
        links[3].set_velocity(&mut engine, Vec3::new(4.0, 0.0, 0.0)).unwrap();
        run(&mut engine, 120, |_| {});
        for pair in links.windows(2) {
            let away = pose(&engine, pair[0]).translation.distance(pose(&engine, pair[1]).translation);
            assert!(away < 0.56, "two links are {away} apart");
        }
        assert!(pose(&engine, links[0]).translation.y > 4.6);
    }
}
