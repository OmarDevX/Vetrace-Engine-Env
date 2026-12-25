use super::*;
use std::sync::Arc;
use crate::components::{BatchForm, BatchedParticle};
use rayon::prelude::*;

/// What `particle_sprite_vertex.wgsl` builds the quad of one sprite from.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct GpuSprite {
    center: [f32; 3],
    size: f32,
    stretch: [f32; 3],
    rotation: f32,
    color: [u16; 4],
    life: [u16; 2],
    picture: u32,
}

impl GpuSprite {
    const ATTRS: [wgpu::VertexAttribute; 5] =
        wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Unorm16x4, 3 => Unorm16x2, 4 => Uint32];

    pub(super) fn layout<'a>() -> wgpu::VertexBufferLayout<'a> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRS,
        }
    }

    fn new(particle: &BatchedParticle) -> Self {
        let share = |value: f32| (value.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16;
        Self {
            center: particle.position.to_array(),
            size: particle.size,
            stretch: particle.stretch.to_array(),
            rotation: particle.rotation,
            color: particle.color.to_array().map(share),
            life: [share(particle.life), share(particle.random)],
            picture: particle.picture,
        }
    }
}

/// The sprites of a particle batch on the GPU.
pub(crate) struct CachedSprites {
    buffer: Arc<wgpu::Buffer>,
    count: u32,
    bounds: (Vec3, Vec3),
    geometry_revision: u64,
    pub(super) last_used_frame: u64,
}

/// Whether the GPU builds an object's quads itself. Soft particle sprites only
/// need what one shader does with them; others are ordinary triangles.
pub(super) fn draws_as_sprites(object: &RenderObject) -> bool {
    object.custom_shader.is_none()
        && object.material.alpha_mode.blends()
        && object.particle_batch.as_ref().is_some_and(|batch| batch.form == BatchForm::Sprites)
}

/// Writes the visible sprites in the order they are drawn, and returns what
/// they lie within.
fn pack_sprites(batch: &RenderParticleBatch, alpha_mode: AlphaMode, sprites: &mut Vec<GpuSprite>) -> (Vec3, Vec3) {
    let parts: Vec<_> = batch
        .particles
        .par_chunks(PARTICLES_PER_TASK)
        .enumerate()
        .map(|(part, particles)| {
            let mut visible = Vec::with_capacity(particles.len());
            let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            for (index, particle) in particles.iter().enumerate().filter(|(_, particle)| particle.is_visible()) {
                let reach = Vec3::splat(particle.size * std::f32::consts::FRAC_1_SQRT_2) + particle.stretch.abs() * 0.5;
                low = low.min(particle.position - reach);
                high = high.max(particle.position + reach);
                let distance = particle.position.distance_squared(batch.camera_position);
                visible.push((distance, (part * PARTICLES_PER_TASK + index) as u32));
            }
            (visible, low, high)
        })
        .collect();
    let low = parts.iter().fold(Vec3::INFINITY, |low, part| low.min(part.1));
    let high = parts.iter().fold(Vec3::NEG_INFINITY, |high, part| high.max(part.2));
    let mut order: Vec<(f32, u32)> = parts.into_iter().flat_map(|part| part.0).collect();
    // Blending needs the farthest first. For adding, any order is right.
    if alpha_mode == AlphaMode::Blend { sort_far_to_near(&mut order); }
    order
        .par_iter()
        .with_min_len(PARTICLES_PER_TASK)
        .map(|(_, index)| GpuSprite::new(&batch.particles[*index as usize]))
        .collect_into_vec(sprites);
    (low, high)
}

const PARTICLES_PER_TASK: usize = 4096;

/// Sorts by distance. Of a great many, those that hardly differ in it stay as
/// they are, which is far quicker than comparing them.
fn sort_far_to_near(order: &mut Vec<(f32, u32)>) {
    if order.len() < 4096 {
        order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        return;
    }
    const LEVELS: usize = 1 << 16;
    let (near, far) = order.iter().fold((f32::INFINITY, 0.0_f32), |(near, far), (distance, _)| (near.min(*distance), far.max(*distance)));
    let scale = (LEVELS - 1) as f32 / (far - near).max(f32::MIN_POSITIVE);
    let level = |distance: f32| ((far - distance) * scale) as usize;
    // Where each level starts, once those before it are counted.
    let mut starts = vec![0_u32; LEVELS + 1];
    for (distance, _) in order.iter() { starts[level(*distance).min(LEVELS - 1) + 1] += 1; }
    for index in 1..starts.len() { starts[index] += starts[index - 1]; }
    let mut sorted = vec![(0.0, 0); order.len()];
    for entry in order.iter() {
        let start = &mut starts[level(entry.0).min(LEVELS - 1)];
        sorted[*start as usize] = *entry;
        *start += 1;
    }
    *order = sorted;
}

impl WgpuRenderer {
    /// Puts an object's sprites on the GPU, unless they still are, and returns
    /// their buffer and what they lie within.
    pub(super) fn prepare_sprites(&mut self, object: &RenderObject) -> Option<(PreparedGeometryBuffers, (Vec3, Vec3))> {
        let batch = object.particle_batch.as_ref()?;
        let (key, frame) = (object.cache_id(), self.scene.scene_cache_frame);
        let kept = self.scene.sprite_cache.get(&key).filter(|kept| kept.geometry_revision == object.geometry_revision);
        if kept.is_none() {
            profile_scope!("geometry.sprites");
            let mut sprites = std::mem::take(&mut self.scene.sprite_scratch);
            let bounds = pack_sprites(batch, object.material.alpha_mode, &mut sprites);
            let bytes: &[u8] = bytemuck::cast_slice(&sprites);
            let buffer = match self.scene.sprite_cache.remove(&key) {
                Some(old) if old.buffer.size() >= bytes.len() as u64 => old.buffer,
                // Room to grow, so that it is not made again every frame.
                _ => Arc::new(self.core.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("vetrace particle sprites"),
                    size: (sprites.len().next_power_of_two().max(64) * std::mem::size_of::<GpuSprite>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })),
            };
            self.core.queue.write_buffer(&buffer, 0, bytes);
            let count = sprites.len() as u32;
            self.scene.sprite_scratch = sprites;
            let kept = CachedSprites { buffer, count, bounds, geometry_revision: object.geometry_revision, last_used_frame: frame };
            self.scene.sprite_cache.insert(key, kept);
        }
        let kept = self.scene.sprite_cache.get_mut(&key)?;
        kept.last_used_frame = frame;
        let buffers = PreparedGeometryBuffers {
            vertex_buffer: kept.buffer.clone(),
            index_buffer: None,
            vertex_count: 4,
            index_count: 0,
            instance_count: kept.count,
        };
        Some((buffers, kept.bounds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprites_are_packed_from_far_to_near_without_hidden_ones() {
        let at = |z: f32| BatchedParticle { position: Vec3::Z * z, size: 1.0, color: Vec4::new(1.0, 0.5, 0.0, 2.0), life: 0.5, picture: 3, ..BatchedParticle::HIDDEN };
        let streak = BatchedParticle { stretch: Vec3::X * 4.0, ..at(4.0) };
        let batch = RenderParticleBatch {
            form: BatchForm::Sprites,
            particles: Arc::new(vec![at(2.0), BatchedParticle::HIDDEN, at(0.0), streak]),
            trails: Arc::default(),
            sheet: [2, 2],
            uv_inset: Vec2::ZERO,
            soft_edges: 0.0,
            ray_traced: true,
            camera_position: Vec3::Z * 10.0,
            camera_rotation: glam::Quat::IDENTITY,
        };
        let mut sprites = vec![GpuSprite::zeroed(); 9];
        let (low, high) = pack_sprites(&batch, AlphaMode::Blend, &mut sprites);
        assert_eq!(sprites.iter().map(|sprite| sprite.center[2]).collect::<Vec<_>>(), [0.0, 2.0, 4.0]);
        assert_eq!((sprites[0].color, sprites[0].life[0], sprites[0].picture), ([65535, 32768, 0, 65535], 32768, 3));
        assert!(high.x > 2.5 && low.x < -2.5 && low.z < -0.5 && high.z > 4.5, "{low} {high}");
        pack_sprites(&batch, AlphaMode::Additive, &mut sprites);
        assert_eq!(sprites.iter().map(|sprite| sprite.center[2]).collect::<Vec<_>>(), [2.0, 0.0, 4.0]);
    }

    #[test]
    fn many_distances_are_sorted_as_well_as_a_few() {
        let distance = |index: u32| (index.wrapping_mul(2_654_435_761) >> 12) as f32 * 1.0e-4 + 3.0;
        let mut order: Vec<(f32, u32)> = (0..20_000).map(|index| (distance(index), index)).collect();
        sort_far_to_near(&mut order);
        let range = order[0].0 - order[order.len() - 1].0;
        assert!(order.windows(2).all(|pair| pair[1].0 <= pair[0].0 + range * 2.0e-5));
        order.sort_by_key(|entry| entry.1);
        assert!(order.iter().enumerate().all(|(index, entry)| *entry == (distance(index as u32), index as u32)));
        let mut alike = vec![(2.0, 7); 5000];
        sort_far_to_near(&mut alike);
        assert_eq!(alike.len(), 5000);
    }
}
