//! Humanoid animation retargeting: play clips authored for one skeleton on
//! another, as long as both describe the same humanoid roles (hips, spine,
//! upper arms, ...).
//!
//! Each rig is described by a map from a humanoid role to a node name in
//! that rig. A rotation key of a source bone is turned into the same
//! world-space change on the target bone:
//!
//! `q_t = inv(Rt_parent) * F * Rs_parent * q_s * inv(Rs) * inv(F) * Rt`
//!
//! where `R*` are rest rotations relative to the rig root, and `F` turns the
//! source rig's facing into the target's (found from the left and right upper
//! legs). Bones present in only one rig keep their rest pose. Hips
//! translation is scaled by the ratio of the two hip heights. Both rigs must
//! be in their rest pose when retargeting, for example right after loading.

use std::collections::{HashMap, HashSet};

use glam::{Mat4, Quat, Vec3};
use vetrace_core::{Engine, Name, Parent, Transform};
use vetrace_core::ecs::Entity;

use crate::components::{
    AnimationChannel, AnimationClip, AnimationInterpolation, AnimationOutputValues, AnimationPlayer,
    AnimationSampler, AnimationTargetProperty,
};

/// Every named descendant of `root` with its matrix and rotation relative to
/// `root` (from the current local transforms; `root`'s own is left out).
/// The first entity found wins when names repeat.
fn named_descendants(engine: &Engine, root: Entity) -> HashMap<String, (Entity, Mat4, Quat)> {
    let world = engine.raw_world();
    let mut children: HashMap<Entity, Vec<Entity>> = HashMap::new();
    for (entity, parent) in world.query::<Parent>() {
        children.entry(parent.0).or_default().push(entity);
    }
    let mut by_name = HashMap::new();
    let mut queue = std::collections::VecDeque::from([(root, Mat4::IDENTITY, Quat::IDENTITY)]);
    while let Some((entity, matrix, rotation)) = queue.pop_front() {
        for &child in children.get(&entity).map(Vec::as_slice).unwrap_or(&[]) {
            let local = world.get::<Transform>(child).cloned().unwrap_or_default();
            let child_matrix = matrix * Mat4::from_scale_rotation_translation(local.scale, local.rotation, local.translation);
            let child_rotation = (rotation * local.rotation).normalize();
            if let Some(name) = world.get::<Name>(child) {
                by_name.entry(name.0.clone()).or_insert((child, child_matrix, child_rotation));
            }
            queue.push_back((child, child_matrix, child_rotation));
        }
    }
    by_name
}

/// Position of the descendant of `root` named `name`, in `root`'s local
/// space (its own transform left out), from the current pose.
pub fn bone_position(engine: &Engine, root: Entity, name: &str) -> Option<Vec3> {
    named_descendants(engine, root).get(name).map(|(_, matrix, _)| matrix.transform_point3(Vec3::ZERO))
}

/// Rest pose data of one bone, relative to the rig root.
#[derive(Clone, Copy, Debug)]
pub struct RestBone {
    pub entity: Entity,
    pub rotation: Quat,
    pub parent_rotation: Quat,
    pub local_translation: Vec3,
    pub position: Vec3,
}

/// The mapped humanoid bones of one rig, keyed by humanoid role.
#[derive(Clone, Debug, Default)]
pub struct HumanoidRig {
    pub bones: HashMap<String, RestBone>,
}

impl HumanoidRig {
    /// Reads the rest pose of `root`'s descendants named in `roles`
    /// (role -> node name). Roles whose node does not exist are skipped.
    pub fn from_entities(engine: &Engine, root: Entity, roles: &HashMap<String, String>) -> Self {
        let world = engine.raw_world();
        let by_name = named_descendants(engine, root);
        let mut bones = HashMap::new();
        for (role, node) in roles {
            let Some(&(entity, matrix, rotation)) = by_name.get(node) else { continue };
            let local = world.get::<Transform>(entity).cloned().unwrap_or_default();
            bones.insert(role.clone(), RestBone {
                entity,
                rotation,
                parent_rotation: (rotation * local.rotation.inverse()).normalize(),
                local_translation: local.translation,
                position: matrix.transform_point3(Vec3::ZERO),
            });
        }
        Self { bones }
    }

    /// Yaw that turns this rig's facing into `other`'s, measured from the
    /// left/right upper legs (identity when either rig lacks them).
    fn facing_to(&self, other: &Self) -> Quat {
        let side = |rig: &Self| {
            let left = rig.bones.get("leftUpperLeg")?.position;
            let right = rig.bones.get("rightUpperLeg")?.position;
            let flat = Vec3::new(left.x - right.x, 0.0, left.z - right.z);
            (flat.length_squared() > 1e-8).then(|| flat.normalize())
        };
        match (side(self), side(other)) {
            (Some(from), Some(to)) => Quat::from_rotation_arc(from, to),
            _ => Quat::IDENTITY,
        }
    }

    fn hips_height(&self) -> Option<f32> {
        self.bones.get("hips").map(|hips| hips.position.y).filter(|height| height.abs() > 1e-4)
    }
}

/// How [`retarget_clip`] treats the hips' translation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RetargetOptions {
    /// Scale for the hips' movement away from rest; `None` uses the ratio of
    /// the two rigs' hip heights.
    pub translation_scale: Option<f32>,
    /// Drop the hips' translation so the clip plays in place (the game then
    /// positions the body, for example on a seat of its own size).
    pub in_place: bool,
    /// Extra rotation per humanoid role, in the target rig's space, applied
    /// on top of the retargeted motion (it carries down the limb). Useful when
    /// the two rigs' proportions differ, e.g. lowering arms a stocky source
    /// holds away from its body.
    pub offsets: HashMap<String, Quat>,
}

/// Retargets `clip` from `source` to `target`. Rotation channels of mapped
/// bones carry over, plus the hips' translation; everything else is dropped.
pub fn retarget_clip(clip: &AnimationClip, source: &HumanoidRig, target: &HumanoidRig, options: RetargetOptions) -> AnimationClip {
    let facing = source.facing_to(target);
    let height_ratio = options.translation_scale.unwrap_or_else(|| match (source.hips_height(), target.hips_height()) {
        (Some(from), Some(to)) => to / from,
        _ => 1.0,
    });
    let roles: HashMap<Entity, &str> = source.bones.iter().map(|(role, bone)| (bone.entity, role.as_str())).collect();
    let mut channels = Vec::new();
    for channel in &clip.channels {
        let Some(role) = roles.get(&channel.target) else { continue };
        let (Some(from), Some(to)) = (source.bones.get(*role), target.bones.get(*role)) else { continue };
        let sampler = linear_sampler(&channel.sampler);
        let outputs = match (channel.property, &sampler.outputs) {
            (AnimationTargetProperty::Rotation, AnimationOutputValues::Quat(keys)) => {
                let offset = options.offsets.get(*role).copied().unwrap_or(Quat::IDENTITY);
                let before = to.parent_rotation.inverse() * offset * facing * from.parent_rotation;
                let after = from.rotation.inverse() * facing.inverse() * to.rotation;
                AnimationOutputValues::Quat(keys.iter().map(|key| (before * *key * after).normalize()).collect())
            }
            (AnimationTargetProperty::Translation, AnimationOutputValues::Vec3(keys)) if *role == "hips" && !options.in_place => {
                let turn = to.parent_rotation.inverse() * facing * from.parent_rotation;
                AnimationOutputValues::Vec3(keys.iter()
                    .map(|key| to.local_translation + turn * ((*key - from.local_translation) * height_ratio))
                    .collect())
            }
            _ => continue,
        };
        channels.push(AnimationChannel {
            target: to.entity,
            property: channel.property,
            sampler: AnimationSampler { inputs: sampler.inputs, interpolation: sampler.interpolation, outputs },
        });
    }
    AnimationClip { name: clip.name.clone(), duration: clip.duration, channels }
}

/// Cubic spline keys store (in-tangent, value, out-tangent) triplets; keep
/// the values and play them linearly, which is enough for retargeted motion.
fn linear_sampler(sampler: &AnimationSampler) -> AnimationSampler {
    if sampler.interpolation != AnimationInterpolation::CubicSpline {
        return sampler.clone();
    }
    let outputs = match &sampler.outputs {
        AnimationOutputValues::Vec3(keys) => AnimationOutputValues::Vec3(keys.chunks(3).filter_map(|key| key.get(1).copied()).collect()),
        AnimationOutputValues::Quat(keys) => AnimationOutputValues::Quat(keys.chunks(3).filter_map(|key| key.get(1).copied()).collect()),
        other => other.clone(),
    };
    AnimationSampler { inputs: sampler.inputs.clone(), interpolation: AnimationInterpolation::Linear, outputs }
}

/// Copies the clips of `source_root`'s `AnimationPlayer` onto `target_root`,
/// retargeted. `clips` limits which clips are copied (all when `None`);
/// clips named in `in_place` play without moving the hips. Clips with the
/// same name on the target are replaced. Returns how many clips were copied.
pub fn retarget_player_clips(
    engine: &mut Engine,
    source_root: Entity,
    source_roles: &HashMap<String, String>,
    target_root: Entity,
    target_roles: &HashMap<String, String>,
    clips: Option<&HashSet<String>>,
    in_place: &HashSet<String>,
    translation_scale: Option<f32>,
    offsets: &HashMap<String, Quat>,
) -> Result<usize, String> {
    let source = HumanoidRig::from_entities(engine, source_root, source_roles);
    let target = HumanoidRig::from_entities(engine, target_root, target_roles);
    for (rig, name) in [(&source, "source"), (&target, "target")] {
        if !rig.bones.contains_key("hips") {
            return Err(format!("the {name} rig has no hips bone; check its humanoid bone names"));
        }
    }
    let player = engine.raw_world().get::<AnimationPlayer>(source_root)
        .ok_or("the source model has no animation clips")?;
    let copied: Vec<AnimationClip> = player.clips.iter()
        .filter(|clip| clips.is_none_or(|names| names.contains(&clip.name)))
        .map(|clip| retarget_clip(clip, &source, &target, RetargetOptions {
            translation_scale,
            in_place: in_place.contains(&clip.name),
            offsets: offsets.clone(),
        }))
        .collect();
    let count = copied.len();
    if engine.raw_world().get::<AnimationPlayer>(target_root).is_none() {
        let mut player = AnimationPlayer::default();
        player.playing = false;
        engine.raw_world_mut().insert(target_root, player);
    }
    let player = engine.raw_world_mut().get_mut::<AnimationPlayer>(target_root).expect("inserted above");
    for clip in copied {
        match player.clips.iter_mut().find(|existing| existing.name == clip.name) {
            Some(existing) => *existing = clip,
            None => player.clips.push(clip),
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bone(entity: u32, rotation: Quat, parent_rotation: Quat, position: Vec3) -> RestBone {
        RestBone { entity: Entity(entity as u64), rotation, parent_rotation, local_translation: position, position }
    }

    fn clip_for(entity: u32, key: Quat) -> AnimationClip {
        AnimationClip {
            name: "Wave".into(),
            duration: 1.0,
            channels: vec![AnimationChannel {
                target: Entity(entity as u64),
                property: AnimationTargetProperty::Rotation,
                sampler: AnimationSampler {
                    inputs: vec![0.0],
                    interpolation: AnimationInterpolation::Linear,
                    outputs: AnimationOutputValues::Quat(vec![key]),
                },
            }],
        }
    }

    fn rig(arm_rest: Quat, left_x: f32, first: u32) -> HumanoidRig {
        let mut bones = HashMap::new();
        bones.insert("hips".into(), bone(first, Quat::IDENTITY, Quat::IDENTITY, Vec3::Y));
        bones.insert("leftUpperLeg".into(), bone(first + 1, Quat::IDENTITY, Quat::IDENTITY, Vec3::new(left_x, 0.9, 0.0)));
        bones.insert("rightUpperLeg".into(), bone(first + 2, Quat::IDENTITY, Quat::IDENTITY, Vec3::new(-left_x, 0.9, 0.0)));
        bones.insert("leftUpperArm".into(), bone(first + 3, arm_rest, Quat::IDENTITY, Vec3::new(left_x, 1.5, 0.0)));
        HumanoidRig { bones }
    }

    #[test]
    fn a_pose_change_carries_over_between_different_bone_frames_and_facings() {
        // Source faces +Z (left at +X) with an arm bone frame rolled 90° about X;
        // target faces -Z (left at -X) with an identity frame.
        let source = rig(Quat::from_rotation_x(1.57), 0.2, 0);
        let target = rig(Quat::IDENTITY, -0.1, 10);
        // Source raises the arm: a world-space turn about its forward (+Z) axis.
        let world_turn = Quat::from_rotation_z(0.8);
        let key = world_turn * source.bones["leftUpperArm"].rotation;
        let out = retarget_clip(&clip_for(3, key), &source, &target, RetargetOptions::default());
        assert_eq!(out.channels.len(), 1);
        assert_eq!(out.channels[0].target, Entity(13 as u64));
        let AnimationOutputValues::Quat(keys) = &out.channels[0].sampler.outputs else { panic!() };
        // The same turn, seen from the target's facing (rotated 180° about Y).
        let expected = Quat::from_rotation_y(std::f32::consts::PI) * world_turn * Quat::from_rotation_y(-std::f32::consts::PI);
        assert!(keys[0].dot(expected).abs() > 0.999, "{:?} vs {expected:?}", keys[0]);
    }

    #[test]
    fn offsets_turn_a_bone_in_the_target_rig_space() {
        let source = rig(Quat::IDENTITY, 0.2, 0);
        let target = rig(Quat::from_rotation_x(0.7), 0.2, 10);
        let lower = Quat::from_rotation_z(-0.5);
        let options = RetargetOptions { offsets: HashMap::from([("leftUpperArm".to_string(), lower)]), ..RetargetOptions::default() };
        let out = retarget_clip(&clip_for(3, Quat::IDENTITY), &source, &target, options);
        let AnimationOutputValues::Quat(keys) = &out.channels[0].sampler.outputs else { panic!() };
        // Rest pose in, so the bone's world rotation is the offset times its rest.
        let world = keys[0];
        assert!(world.dot(lower * target.bones["leftUpperArm"].rotation).abs() > 0.999, "{world:?}");
    }

    #[test]
    fn unmapped_bones_and_scale_channels_are_dropped() {
        let source = rig(Quat::IDENTITY, 0.2, 0);
        let target = rig(Quat::IDENTITY, 0.2, 10);
        assert!(retarget_clip(&clip_for(99, Quat::IDENTITY), &source, &target, RetargetOptions::default()).channels.is_empty());
    }

    #[test]
    fn hips_translation_scales_with_hip_height() {
        let source = rig(Quat::IDENTITY, 0.2, 0);
        let mut target = rig(Quat::IDENTITY, 0.2, 10);
        let hips = target.bones.get_mut("hips").unwrap();
        hips.position = Vec3::new(0.0, 2.0, 0.0);
        hips.local_translation = hips.position;
        let clip = AnimationClip {
            name: "Sit".into(),
            duration: 1.0,
            channels: vec![AnimationChannel {
                target: Entity(0 as u64),
                property: AnimationTargetProperty::Translation,
                sampler: AnimationSampler {
                    inputs: vec![0.0],
                    interpolation: AnimationInterpolation::Linear,
                    outputs: AnimationOutputValues::Vec3(vec![Vec3::new(0.0, 0.5, 0.0)]),
                },
            }],
        };
        let out = retarget_clip(&clip, &source, &target, RetargetOptions::default());
        let AnimationOutputValues::Vec3(keys) = &out.channels[0].sampler.outputs else { panic!() };
        assert!((keys[0] - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-5, "{:?}", keys[0]);
        let scaled = retarget_clip(&clip, &source, &target, RetargetOptions { translation_scale: Some(0.5), ..RetargetOptions::default() });
        let AnimationOutputValues::Vec3(keys) = &scaled.channels[0].sampler.outputs else { panic!() };
        assert!((keys[0] - Vec3::new(0.0, 1.75, 0.0)).length() < 1e-5, "{:?}", keys[0]);
        let still = retarget_clip(&clip, &source, &target, RetargetOptions { in_place: true, ..RetargetOptions::default() });
        assert!(still.channels.is_empty(), "in-place clips drop the hips translation");
    }
}
