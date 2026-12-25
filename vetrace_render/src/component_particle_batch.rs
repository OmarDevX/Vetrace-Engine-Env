use super::*;
use std::sync::Arc;

/// One particle of a [`ParticleBatch`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatchedParticle {
    /// Center in world space.
    pub position: Vec3,
    /// Width and height of a sprite in world units, or the scale of a mesh.
    /// Zero leaves the particle out.
    pub size: f32,
    /// Turn in radians: of a sprite around the view direction, of a mesh around
    /// `axis`.
    pub rotation: f32,
    pub axis: Vec3,
    /// Multiplies the picture, its alpha, and the material's emission. 0 to 1.
    pub color: Vec4,
    /// Lengthens a sprite by this world-space vector and points its top along
    /// it, for streaks such as sparks. Zero for ordinary sprites.
    pub stretch: Vec3,
    /// Which picture of the batch's sheet a sprite shows, counted from the top
    /// left in reading order.
    pub picture: u32,
    /// How much of its life is over, from 0 to 1, and a number of its own from
    /// 0 to 1. Custom shaders find them in `lightmap_uv`.
    pub life: f32,
    pub random: f32,
}

impl BatchedParticle {
    /// A particle that draws nothing, to keep a place in the batch.
    pub const HIDDEN: Self = Self {
        position: Vec3::ZERO,
        size: 0.0,
        rotation: 0.0,
        axis: Vec3::Y,
        color: Vec4::ZERO,
        stretch: Vec3::ZERO,
        picture: 0,
        life: 0.0,
        random: 0.0,
    };

    pub fn is_visible(&self) -> bool {
        self.size > 0.0 && self.color.w > 0.0 && self.size.is_finite() && self.position.is_finite() && self.stretch.is_finite()
    }
}

/// What the particles of a [`ParticleBatch`] look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BatchForm {
    /// Pictures that face the main camera.
    #[default]
    Sprites,
    /// Ribbons along the batch's `trails` that face the main camera. The
    /// picture's top is at the front.
    Trails,
    /// Copies of the entity's own mesh or shape, which is not drawn itself.
    Meshes,
}

/// Points in the trail of each particle of a [`ParticleBatch`].
pub const TRAIL_POINTS: usize = 14;

/// Many particles, drawn together as one object.
///
/// The entity's `Material` styles sprites and trails as it does a `Sprite3D`,
/// and meshes as usual. Its transform is ignored. This is not saved with a
/// scene.
///
/// A particle that keeps its index from frame to frame gets correct motion in
/// the path tracer, so hide particles rather than removing them from the middle.
#[derive(Clone, Debug)]
pub struct ParticleBatch {
    pub form: BatchForm,
    /// Used for sprites and trails when the material has no
    /// `base_color_texture`.
    pub fallback_texture: Option<TextureHandle>,
    /// Columns and rows of pictures in the texture.
    pub sheet: [u32; 2],
    /// Sprites and trails fade out over this distance before they cut into
    /// geometry or the camera. Zero turns that off.
    pub soft_edges: f32,
    /// Whether the path tracer lets rays hit the particles. Otherwise the normal
    /// renderer draws them over its picture.
    pub ray_traced: bool,
    particles: Arc<Vec<BatchedParticle>>,
    trails: Arc<Vec<Vec3>>,
    revision: u64,
}

impl Default for ParticleBatch {
    fn default() -> Self {
        Self {
            form: BatchForm::default(),
            fallback_texture: None,
            sheet: [1, 1],
            soft_edges: 0.0,
            ray_traced: true,
            particles: Arc::default(),
            trails: Arc::default(),
            revision: 0,
        }
    }
}

impl ParticleBatch {
    pub fn particles(&self) -> &[BatchedParticle] { &self.particles }

    /// The particles and their trails for editing, which marks them as changed.
    ///
    /// For [`BatchForm::Trails`], every particle needs [`TRAIL_POINTS`]
    /// world-space points in a row, from the front to the end.
    pub fn edit(&mut self) -> (&mut Vec<BatchedParticle>, &mut Vec<Vec3>) {
        self.revision = self.revision.wrapping_add(1);
        (Arc::make_mut(&mut self.particles), Arc::make_mut(&mut self.trails))
    }

    pub(crate) fn shared_particles(&self) -> Arc<Vec<BatchedParticle>> { self.particles.clone() }
    pub(crate) fn shared_trails(&self) -> Arc<Vec<Vec3>> { self.trails.clone() }
    pub(crate) fn revision(&self) -> u64 { self.revision }

    /// The particles' combined color, for a light that stands in for their
    /// glow: the average over the visible ones, weighted by how opaque they are.
    pub(crate) fn average_color(&self) -> Vec3 {
        let (color, count) = self
            .particles
            .iter()
            .filter(|particle| particle.is_visible())
            .fold((Vec3::ZERO, 0.0_f32), |(color, count), particle| {
                (color + particle.color.truncate() * particle.color.w, count + 1.0)
            });
        color / count.max(1.0)
    }
}
