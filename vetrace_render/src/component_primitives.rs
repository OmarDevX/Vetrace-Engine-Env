use super::*;
use crate::resources::Camera;
use glam::{Mat3, Quat};
use vetrace_core::components::builtins::GlobalTransform;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, vetrace_core::VetraceEnum)]
pub enum PrimitiveShape {
    Cube,
    Sphere,
    Capsule,
    Plane,
    Quad,
}

impl Default for PrimitiveShape {
    fn default() -> Self { Self::Cube }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Shape {
    pub primitive: PrimitiveShape,
    pub size: Vec3,
}

/// A picture in the 3D scene, drawn once across a flat rectangle.
///
/// The entity's `Material` supplies everything but the picture: tint, alpha,
/// roughness and so on. An `Opaque` material still blends, because most sprites
/// have see-through corners; use `AlphaMode::Mask` for hard edges and shadows
/// from the normal renderer. A material that is emissive but has no emissive
/// texture glows in the shape and colours of the picture.
///
/// Give a sprite its own entity: one that also has a `Shape` or a mesh draws
/// only that.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sprite3D {
    /// Runtime texture handle, which scene loading restores from `texture_path`.
    /// Without one the material's `base_color_texture` is used.
    #[serde(skip)]
    pub texture: Option<TextureHandle>,
    /// Portable project/scene-relative texture path.
    #[serde(alias = "texture")]
    pub texture_path: Option<String>,
    /// Width and height in world units before applying `Transform::scale`.
    /// A negative size mirrors the picture.
    pub size: Vec2,
    /// Keep facing the main camera, ignoring the entity's rotation. Other
    /// sprites are upright and face the entity's +Z.
    pub billboard: bool,
}

impl Default for Sprite3D {
    fn default() -> Self {
        Self { texture: None, texture_path: None, size: Vec2::ONE, billboard: true }
    }
}

impl Sprite3D {
    /// Where the sprite is drawn: the transform that turns a 1x1
    /// `PrimitiveShape::Quad` into it, or `None` if it has no size.
    pub fn quad_transform(&self, transform: &GlobalTransform, camera: &Camera) -> Option<GlobalTransform> {
        let size = (self.size * transform.scale.truncate()).abs();
        if !(size.is_finite() && size.min_element() > 0.0 && transform.translation.is_finite()) {
            return None;
        }
        let facing = if self.billboard { camera_rotation(camera)? } else { transform.rotation };
        Some(GlobalTransform {
            translation: transform.translation,
            // The quad lies flat, with the top of the picture towards -Z.
            rotation: (facing * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).normalize(),
            scale: Vec3::new(size.x, 1.0, size.y),
        })
    }
}

/// Rotation whose +X, +Y and +Z point to the right, up, and back at the camera.
pub(crate) fn camera_rotation(camera: &Camera) -> Option<Quat> {
    let back = (camera.position - camera.target).try_normalize()?;
    let right = camera.up.cross(back).try_normalize().unwrap_or_else(|| back.any_orthonormal_vector());
    Some(Quat::from_mat3(&Mat3::from_cols(right, back.cross(right), back)))
}

/// Generic screen-space rectangle primitive.
///
/// This is intentionally not a crosshair/HUD component. Games and UI plugins can
/// use it for any simple overlay rectangle while the renderer stays policy-free.
/// `anchor` is normalized screen space where (0,0) is top-left and (1,1) is
/// bottom-right. `offset_px` and `size_px` are physical pixels.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScreenSpaceRect {
    pub anchor: Vec2,
    pub offset_px: Vec2,
    pub size_px: Vec2,
    pub z_order: i32,
}

impl Default for ScreenSpaceRect {
    fn default() -> Self {
        Self {
            anchor: Vec2::new(0.5, 0.5),
            offset_px: Vec2::ZERO,
            size_px: Vec2::new(16.0, 2.0),
            z_order: 0,
        }
    }
}
