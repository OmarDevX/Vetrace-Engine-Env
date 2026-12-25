use super::*;
use std::sync::Arc;

/// One sprite of a [`SpriteBatch3D`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatchedSprite {
    /// Center in world space.
    pub position: Vec3,
    /// Width and height in world units. Zero leaves the sprite out.
    pub size: f32,
    /// Turn around the view direction, in radians.
    pub rotation: f32,
    /// Multiplies the picture, its alpha, and the material's emission. 0 to 1.
    pub color: Vec4,
    /// Lengthens the sprite by this world-space vector and points its top along
    /// it, for streaks such as sparks. Zero for ordinary sprites.
    pub stretch: Vec3,
}

impl BatchedSprite {
    /// A sprite that draws nothing, to keep a place in the batch.
    pub const HIDDEN: Self =
        Self { position: Vec3::ZERO, size: 0.0, rotation: 0.0, color: Vec4::ZERO, stretch: Vec3::ZERO };

    pub fn is_visible(&self) -> bool {
        self.size > 0.0 && self.color.w > 0.0 && self.size.is_finite() && self.position.is_finite() && self.stretch.is_finite()
    }
}

/// Many sprites that face the main camera, drawn together as one object.
///
/// The entity's `Material` styles them as it does a `Sprite3D`, and its
/// transform is ignored. The entity may have a mesh or shape of its own too.
/// This is what particles are drawn with; it is not saved with a scene.
///
/// A sprite that keeps its index from frame to frame gets correct motion in the
/// path tracer, so hide sprites rather than removing them from the middle.
#[derive(Clone, Debug, Default)]
pub struct SpriteBatch3D {
    /// Used when the material has no `base_color_texture`.
    pub fallback_texture: Option<TextureHandle>,
    sprites: Arc<Vec<BatchedSprite>>,
    revision: u64,
}

impl SpriteBatch3D {
    pub fn sprites(&self) -> &[BatchedSprite] { &self.sprites }

    /// The sprites for editing, which marks them as changed.
    pub fn sprites_mut(&mut self) -> &mut Vec<BatchedSprite> {
        self.revision = self.revision.wrapping_add(1);
        Arc::make_mut(&mut self.sprites)
    }

    pub(crate) fn shared_sprites(&self) -> Arc<Vec<BatchedSprite>> { self.sprites.clone() }
    pub(crate) fn revision(&self) -> u64 { self.revision }

    /// The sprites' combined color, for a light that stands in for their glow:
    /// the average over the visible ones, weighted by how opaque they are.
    pub(crate) fn average_color(&self) -> Vec3 {
        let (color, count) = self
            .sprites
            .iter()
            .filter(|sprite| sprite.is_visible())
            .fold((Vec3::ZERO, 0.0_f32), |(color, count), sprite| {
                (color + sprite.color.truncate() * sprite.color.w, count + 1.0)
            });
        color / count.max(1.0)
    }
}
