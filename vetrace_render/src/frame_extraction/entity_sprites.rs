use super::*;

/// The quad that draws a `Sprite3D`.
pub(super) struct SpriteObject {
    pub(super) transform: GlobalTransform,
    pub(super) shape: Shape,
    pub(super) material: Material,
    pub(super) quad: RenderSpriteQuad,
    pub(super) geometry_revision: u64,
}

/// Adapts a material to sprites, and returns how far to stay away from the
/// picture's edges, in texture coordinates.
pub(super) fn style_sprite(material: &mut Material, assets: Option<&RenderAssets>) -> Vec2 {
    // The quads' own coordinates already fit the picture to them.
    material.uv_scale = Vec2::ONE;
    if material.alpha_mode == AlphaMode::Opaque {
        material.alpha_mode = AlphaMode::Blend;
    }
    if material.emissive.max_element() > 0.0 && material.emissive_texture.is_none() {
        material.emissive_texture = material.base_color_texture;
    }

    // Textures repeat, so sampling right at an edge would mix in the opposite
    // one. Stop at the centres of the outermost texels.
    material
        .base_color_texture
        .and_then(|handle| assets?.textures.get(&handle.0))
        .map_or(Vec2::ZERO, |texture| {
            0.5 / Vec2::new(texture.width.max(1) as f32, texture.height.max(1) as f32)
        })
}

pub(super) fn sprite_object(
    sprite: &Sprite3D,
    transform: &GlobalTransform,
    mut material: Material,
    assets: Option<&RenderAssets>,
    camera: &Camera,
) -> Option<SpriteObject> {
    let place = sprite.quad_transform(transform, camera)?;
    material.base_color_texture = sprite.texture.or(material.base_color_texture);
    let mut uv_min = style_sprite(&mut material, assets);
    let mut uv_max = Vec2::ONE - uv_min;
    let size = sprite.size * transform.scale.truncate();
    if size.x < 0.0 { std::mem::swap(&mut uv_min.x, &mut uv_max.x); }
    if size.y < 0.0 { std::mem::swap(&mut uv_min.y, &mut uv_max.y); }

    // Sprites with the same coordinates share one mesh, whatever their size.
    let mut geometry_revision = 0x7370_7269_7465_u64;
    reflection_hash_vec2(&mut geometry_revision, uv_min);
    reflection_hash_vec2(&mut geometry_revision, uv_max);

    Some(SpriteObject {
        transform: place,
        shape: Shape { primitive: PrimitiveShape::Quad, size: Vec3::ONE },
        material,
        quad: RenderSpriteQuad { uv_min, uv_max, billboard: sprite.billboard },
        geometry_revision,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::TextureHandle;
    use glam::Quat;

    fn camera(position: Vec3, target: Vec3) -> Camera { Camera { position, target, ..Camera::default() } }

    fn frame_with(camera: Camera, transform: Transform, sprite: Sprite3D, material: Material) -> RenderFrame {
        let mut engine = Engine::new();
        engine.insert_resource(camera);
        engine.spawn_actor("sprite").with(transform).with(sprite).with(material).build();
        build_render_frame(&engine)
    }

    /// Where the picture's right, top and front point in the world.
    fn axes(object: &RenderObject) -> [Vec3; 3] {
        [Vec3::X, Vec3::NEG_Z, Vec3::Y].map(|axis| object.transform.rotation * axis)
    }

    fn assert_axes(object: &RenderObject, expected: [Vec3; 3]) {
        for (actual, expected) in axes(object).into_iter().zip(expected) {
            assert!(actual.abs_diff_eq(expected, 1.0e-5), "{:?} is not {expected:?}", axes(object));
        }
    }

    #[test]
    fn billboards_face_the_camera_and_others_keep_their_rotation() {
        let turned = Transform { rotation: Quat::from_rotation_y(0.7), scale: Vec3::new(2.0, 3.0, 1.0), ..Transform::default() };
        let from_the_side = camera(Vec3::new(5.0, 0.0, 0.0), Vec3::ZERO);

        let sprite = Sprite3D { size: Vec2::new(1.5, 1.0), ..Sprite3D::default() };
        let frame = frame_with(from_the_side.clone(), turned.clone(), sprite.clone(), Material::default());
        assert_axes(&frame.objects[0], [Vec3::NEG_Z, Vec3::Y, Vec3::X]);
        assert_eq!(frame.objects[0].transform.scale, Vec3::new(3.0, 1.0, 3.0));

        let frame = frame_with(from_the_side, turned.clone(), Sprite3D { billboard: false, ..sprite }, Material::default());
        assert_axes(&frame.objects[0], [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| turned.rotation * axis));
    }

    #[test]
    fn a_billboard_seen_from_straight_above_still_faces_the_camera() {
        let above = camera(Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO);
        let frame = frame_with(above, Transform::default(), Sprite3D::default(), Material::default());
        assert!(axes(&frame.objects[0])[2].abs_diff_eq(Vec3::Y, 1.0e-5));
    }

    #[test]
    fn a_sprite_blends_and_glows_in_the_shape_of_its_picture() {
        let picture = Some(TextureHandle(3));
        let sprite = Sprite3D { texture: picture, ..Sprite3D::default() };
        let fire = Material { emissive: Vec3::X, uv_scale: Vec2::splat(4.0), ..Material::default() };
        let frame = frame_with(Camera::default(), Transform::default(), sprite.clone(), fire);
        let material = &frame.objects[0].material;
        assert_eq!((material.base_color_texture, material.emissive_texture), (picture, picture));
        assert_eq!((material.alpha_mode, material.uv_scale), (AlphaMode::Blend, Vec2::ONE));

        let leaf = Material { alpha_mode: AlphaMode::Mask, ..Material::default() };
        let frame = frame_with(Camera::default(), Transform::default(), sprite, leaf);
        assert_eq!(frame.objects[0].material.alpha_mode, AlphaMode::Mask);
    }

    #[test]
    fn negative_sizes_mirror_and_empty_ones_draw_nothing() {
        let sized = |size| {
            let sprite = Sprite3D { size, ..Sprite3D::default() };
            frame_with(Camera::default(), Transform::default(), sprite, Material::default()).objects
        };
        let quad = sized(Vec2::new(-1.0, 1.0))[0].sprite.unwrap();
        assert_eq!((quad.uv_min, quad.uv_max), (Vec2::X, Vec2::Y));
        assert!(sized(Vec2::new(0.0, 1.0)).is_empty());
    }

    #[test]
    fn a_renderable_sprite_is_one_object_and_a_shape_goes_before_it() {
        let mut engine = Engine::new();
        let renderable = Renderable { visible: true, ..Renderable::default() };
        let actor = engine.spawn_actor("sprite").with(Transform::default()).with(Sprite3D::default()).with(renderable).build();
        let frame = build_render_frame(&engine);
        assert_eq!((frame.objects.len(), frame.sprites.len()), (1, 1));
        assert!(frame.objects[0].sprite.is_some(), "not the cube that stands in for a missing mesh");

        actor.insert(&mut engine, Shape { primitive: PrimitiveShape::Sphere, size: Vec3::ONE }).unwrap();
        let frame = build_render_frame(&engine);
        assert_eq!(frame.objects.len(), 1);
        assert!(frame.objects[0].sprite.is_none());
    }

    #[test]
    fn turning_the_camera_does_not_recapture_reflections() {
        let mut engine = Engine::new();
        engine.spawn_actor("sprite").with(Transform::default()).with(Sprite3D::default()).build();
        engine.spawn_actor("probe").with(Transform::default()).with(ReflectionProbe { capture_mode: ReflectionProbeCaptureMode::Realtime, ..ReflectionProbe::default() }).build();
        let mut seen_from = |camera: Camera| {
            engine.insert_resource(camera);
            let frame = build_render_frame(&engine);
            (frame.reflection_global_signature, frame.reflection_layer_signatures)
        };
        let seen = seen_from(camera(Vec3::Z * 5.0, Vec3::ZERO));
        assert_ne!(seen.1, [0; 32]);
        assert_eq!(seen, seen_from(camera(Vec3::X * 5.0, Vec3::ZERO)));
    }
}
