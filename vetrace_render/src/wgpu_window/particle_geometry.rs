use super::*;
use crate::components::{BatchForm, BatchedParticle, TRAIL_POINTS};
use rayon::prelude::*;

/// Corners along a trail.
const TRAIL_VERTICES: usize = TRAIL_POINTS * 2;

/// The vertices of all particles, relative to the object's center.
///
/// Room is kept for a power of two of them, so that the buffers keep their size
/// while particles come and go. Every particle keeps the vertices of its index,
/// for motion vectors; only the order in which they are drawn changes.
pub(super) fn particle_geometry(object: &RenderObject, batch: &RenderParticleBatch, assets: Option<&RenderAssets>) -> Option<IndexedGeometry> {
    let capacity = batch.particles.len().next_power_of_two().max(8);
    let origin = object.transform.translation;
    let particle = |index: usize| batch.particles.get(index).filter(|particle| particle.is_visible());

    let (vertices, triangles) = match batch.form {
        BatchForm::Sprites => {
            let quads: Vec<[GpuVertex; 4]> = (0..capacity)
                .into_par_iter()
                .with_min_len(1024)
                .map(|index| particle(index).map_or([HIDDEN; 4], |particle| sprite_corners(batch, particle, origin)))
                .collect();
            (quads.into_flattened(), vec![0, 3, 2, 0, 2, 1])
        }
        BatchForm::Trails => {
            let trails: Vec<[GpuVertex; TRAIL_VERTICES]> = (0..capacity)
                .into_par_iter()
                .with_min_len(256)
                .map(|index| {
                    let points = batch.trails.get(index * TRAIL_POINTS..(index + 1) * TRAIL_POINTS);
                    match particle(index).zip(points) {
                        Some((particle, points)) => trail_corners(batch, particle, points, origin),
                        None => [HIDDEN; TRAIL_VERTICES],
                    }
                })
                .collect();
            let strip = (0..TRAIL_POINTS as u32 - 1).flat_map(|row| [0, 2, 3, 0, 3, 1].map(|corner| row * 2 + corner)).collect();
            (trails.into_flattened(), strip)
        }
        BatchForm::Meshes => {
            let IndexedGeometry { vertices: model, indices } = own_geometry(object, assets, 0.0)?;
            let triangles = indices.unwrap_or_else(|| (0..model.len() as u32).collect());
            let mut vertices = vec![HIDDEN; capacity * model.len()];
            vertices.par_chunks_mut(model.len()).with_min_len(16).enumerate().for_each(|(index, copy)| {
                if let Some(particle) = particle(index) { place_mesh(copy, &model, particle, origin); }
            });
            (vertices, triangles)
        }
    };

    let mut order: Vec<(f32, u32)> = batch
        .particles
        .iter()
        .enumerate()
        .filter(|(_, particle)| particle.is_visible())
        .map(|(index, particle)| (particle.position.distance_squared(batch.camera_position), index as u32))
        .collect();
    // Blending needs the farthest first. For adding, any order is right.
    if object.material.alpha_mode == AlphaMode::Blend { order.par_sort_unstable_by(|a, b| b.0.total_cmp(&a.0)); }
    let stride = (vertices.len() / capacity) as u32;
    // Triangles without an area fill the rest.
    let mut indices = vec![0; capacity * triangles.len()];
    indices.par_chunks_mut(triangles.len()).with_min_len(1024).zip(&order).for_each(|(drawn, (_, index))| {
        for (drawn, corner) in drawn.iter_mut().zip(&triangles) { *drawn = index * stride + corner; }
    });
    Some(IndexedGeometry { vertices, indices: Some(indices) })
}

const HIDDEN: GpuVertex = GpuVertex {
    position: [0.0; 3],
    normal: [0.0, 0.0, 1.0],
    uv: [0.0; 2],
    color: [0.0; 4],
    tangent: [1.0, 0.0, 0.0, 1.0],
    lightmap_uv: [0.0; 2],
};

fn particle_color(particle: &BatchedParticle) -> [f32; 4] { particle.color.clamp(Vec4::ZERO, Vec4::ONE).to_array() }

/// Texture coordinates of the top left and bottom right of a particle's picture.
fn picture(batch: &RenderParticleBatch, particle: &BatchedParticle) -> (Vec2, Vec2) {
    let [columns, rows] = batch.sheet;
    let index = particle.picture % columns.saturating_mul(rows);
    let size = Vec2::new(columns as f32, rows as f32).recip();
    let corner = Vec2::new((index % columns) as f32, (index / columns) as f32) * size;
    (corner + batch.uv_inset, corner + size - batch.uv_inset)
}

fn sprite_corners(batch: &RenderParticleBatch, particle: &BatchedParticle, origin: Vec3) -> [GpuVertex; 4] {
    let [right, up] = [Vec3::X, Vec3::Y].map(|axis| batch.camera_rotation * axis);
    let to_camera = batch.camera_position - particle.position;
    let length = particle.stretch.length();
    let streak = particle.stretch.cross(to_camera).try_normalize().filter(|_| length > 1.0e-4);
    let half = particle.size * 0.5;
    let (x, y) = match streak {
        Some(side) => (side * half, particle.stretch / length * (half + length * 0.5)),
        None => {
            let (sin, cos) = particle.rotation.sin_cos();
            ((right * cos + up * sin) * half, (up * cos - right * sin) * half)
        }
    };
    let (from, to) = picture(batch, particle);
    let blank = GpuVertex {
        normal: x.cross(y).normalize_or_zero().to_array(),
        tangent: x.normalize_or_zero().extend(1.0).to_array(),
        color: particle_color(particle),
        lightmap_uv: [particle.life, particle.random],
        ..HIDDEN
    };
    let center = particle.position - origin;
    let corner = |position: Vec3, u: f32, v: f32| GpuVertex { position: position.to_array(), uv: [u, v], ..blank };
    [
        corner(center - x + y, from.x, from.y),
        corner(center + x + y, to.x, from.y),
        corner(center + x - y, to.x, to.y),
        corner(center - x - y, from.x, to.y),
    ]
}

/// Two corners at every point, that get closer towards the end.
fn trail_corners(batch: &RenderParticleBatch, particle: &BatchedParticle, points: &[Vec3], origin: Vec3) -> [GpuVertex; TRAIL_VERTICES] {
    let (from, to) = picture(batch, particle);
    let color = particle_color(particle);
    let last = points.len() - 1;
    let mut side = batch.camera_rotation * Vec3::X;
    let mut vertices = [HIDDEN; TRAIL_VERTICES];
    for (index, pair) in vertices.chunks_exact_mut(2).enumerate() {
        let point = points[index];
        let along = points[index.saturating_sub(1)] - points[(index + 1).min(last)];
        let to_camera = batch.camera_position - point;
        // Where it stood still, or flies straight at the camera, any side will do.
        side = along.cross(to_camera).try_normalize().unwrap_or(side);
        let share = index as f32 / last as f32;
        let half = side * particle.size * 0.5 * (1.0 - share);
        let blank = GpuVertex {
            normal: to_camera.normalize_or_zero().to_array(),
            tangent: side.extend(1.0).to_array(),
            color,
            lightmap_uv: [particle.life, particle.random],
            ..HIDDEN
        };
        let v = from.y + (to.y - from.y) * share;
        pair[0] = GpuVertex { position: (point - origin - half).to_array(), uv: [from.x, v], ..blank };
        pair[1] = GpuVertex { position: (point - origin + half).to_array(), uv: [to.x, v], ..blank };
    }
    vertices
}

fn place_mesh(copy: &mut [GpuVertex], model: &[GpuVertex], particle: &BatchedParticle, origin: Vec3) {
    let turn = glam::Quat::from_axis_angle(particle.axis.try_normalize().unwrap_or(Vec3::Y), particle.rotation);
    let center = particle.position - origin;
    let color = Vec4::from(particle_color(particle));
    for (vertex, model) in copy.iter_mut().zip(model) {
        let [x, y, z, handedness] = model.tangent;
        *vertex = GpuVertex {
            position: (center + turn * (Vec3::from(model.position) * particle.size)).to_array(),
            normal: (turn * Vec3::from(model.normal)).to_array(),
            uv: model.uv,
            color: (Vec4::from(model.color) * color).to_array(),
            tangent: (turn * Vec3::new(x, y, z)).extend(handedness).to_array(),
            lightmap_uv: [particle.life, particle.random],
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vetrace_core::Entity;

    fn dot(position: Vec3) -> BatchedParticle {
        BatchedParticle { position, size: 2.0, color: Vec4::ONE, ..BatchedParticle::HIDDEN }
    }

    fn batch(form: BatchForm, particles: Vec<BatchedParticle>) -> RenderParticleBatch {
        RenderParticleBatch {
            form,
            particles: Arc::new(particles),
            trails: Arc::default(),
            sheet: [1, 1],
            uv_inset: Vec2::ZERO,
            soft_edges: 0.0,
            ray_traced: true,
            camera_position: Vec3::Z * 10.0,
            camera_rotation: glam::Quat::IDENTITY,
        }
    }

    fn geometry(batch: RenderParticleBatch, alpha_mode: AlphaMode) -> IndexedGeometry {
        let object = RenderObject {
            entity: Entity(1),
            name: None,
            transform: Default::default(),
            shape: Some(Shape { primitive: PrimitiveShape::Cube, size: Vec3::ONE }),
            mesh: None,
            material: Material { alpha_mode, ..Material::default() },
            custom_shader: None,
            outline: None,
            skin: None,
            sprite: None,
            particle_batch: None,
            geometry_revision: 0,
            render_layers: u32::MAX,
            baked_lightmap: None,
            baked_probes: None,
        };
        particle_geometry(&object, &batch, None).unwrap()
    }

    fn sprites(particles: Vec<BatchedParticle>, alpha_mode: AlphaMode) -> IndexedGeometry {
        geometry(batch(BatchForm::Sprites, particles), alpha_mode)
    }

    /// The sprites in the order they are drawn.
    fn drawn(geometry: &IndexedGeometry) -> Vec<u32> {
        geometry.indices.as_ref().unwrap().chunks(6).filter(|quad| quad[0] != quad[1]).map(|quad| quad[0] / 4).collect()
    }

    #[test]
    fn blended_sprites_are_drawn_from_far_to_near_and_keep_their_vertices() {
        let particles = vec![dot(Vec3::Z * 3.0), BatchedParticle::HIDDEN, dot(Vec3::ZERO), dot(Vec3::Z * 6.0)];
        let blended = sprites(particles.clone(), AlphaMode::Blend);
        assert_eq!(drawn(&blended), [2, 0, 3]);
        assert_eq!(drawn(&sprites(particles, AlphaMode::Mask)), [0, 2, 3]);
        assert_eq!(blended.vertices[12].position, [-1.0, 1.0, 6.0]);
        assert_eq!((blended.vertices[12].normal, blended.vertices[12].uv), ([0.0, 0.0, 1.0], [0.0, 0.0]));
    }

    #[test]
    fn buffers_keep_their_size_while_particles_come_and_go() {
        let size = |count: usize| {
            let geometry = sprites(vec![dot(Vec3::ZERO); count], AlphaMode::Blend);
            (geometry.vertices.len(), geometry.indices.unwrap().len())
        };
        assert_eq!(size(33), size(64));
        assert!(size(65) > size(64));
    }

    #[test]
    fn streaks_lie_along_their_motion() {
        let streak = BatchedParticle { stretch: Vec3::X * 4.0, ..dot(Vec3::ZERO) };
        let corners: Vec<Vec3> = sprites(vec![streak], AlphaMode::Blend).vertices[..4].iter().map(|v| Vec3::from(v.position)).collect();
        // Its top points right: six units long, two wide.
        assert!((corners[0] - corners[3]).abs_diff_eq(Vec3::X * 6.0, 1.0e-4), "{corners:?}");
        assert!(((corners[1] - corners[0]).length() - 2.0).abs() < 1.0e-4);
    }

    #[test]
    fn a_sheet_is_read_like_a_page() {
        let sheet = |picture| {
            let particle = BatchedParticle { picture, ..dot(Vec3::ZERO) };
            let batch = RenderParticleBatch { sheet: [4, 2], uv_inset: Vec2::splat(0.01), ..batch(BatchForm::Sprites, vec![particle]) };
            let vertices = geometry(batch, AlphaMode::Blend).vertices;
            [vertices[0].uv, vertices[2].uv].map(Vec2::from)
        };
        let near = |[a, b]: [Vec2; 2], c: Vec2, d: Vec2| a.abs_diff_eq(c, 1.0e-6) && b.abs_diff_eq(d, 1.0e-6);
        assert!(near(sheet(1), Vec2::new(0.26, 0.01), Vec2::new(0.49, 0.49)), "{:?}", sheet(1));
        assert!(near(sheet(6), Vec2::new(0.51, 0.51), Vec2::new(0.74, 0.99)), "{:?}", sheet(6));
        assert_eq!(sheet(9), sheet(1), "it starts over after the last one");
    }

    #[test]
    fn a_trail_follows_its_points_and_narrows() {
        let points: Vec<Vec3> = (0..TRAIL_POINTS).map(|i| Vec3::NEG_X * i as f32).collect();
        let batch = RenderParticleBatch { trails: Arc::new(points.clone()), ..batch(BatchForm::Trails, vec![dot(Vec3::ZERO)]) };
        let geometry = geometry(batch, AlphaMode::Blend);
        assert_eq!(geometry.vertices.len(), 8 * TRAIL_VERTICES);
        let pair = |index: usize| [0, 1].map(|side| Vec3::from(geometry.vertices[index * 2 + side].position));
        let width = |index: usize| pair(index)[0].distance(pair(index)[1]);
        for (index, point) in points.iter().enumerate() {
            assert!(((pair(index)[0] + pair(index)[1]) * 0.5).abs_diff_eq(*point, 1.0e-4));
        }
        assert!((width(0) - 2.0).abs() < 1.0e-4 && width(5) < width(4) && width(TRAIL_POINTS - 1) < 1.0e-4);
        // Its front faces the camera, as the one of sprites does.
        let corners: Vec<Vec3> = geometry.indices.unwrap()[..3].iter().map(|index| Vec3::from(geometry.vertices[*index as usize].position)).collect();
        assert!((corners[1] - corners[0]).cross(corners[2] - corners[0]).z.abs() > 0.1);
    }

    #[test]
    fn meshes_are_scaled_turned_and_tinted_copies() {
        let half_turn = BatchedParticle { rotation: std::f32::consts::PI, color: Vec4::new(1.0, 0.5, 0.0, 1.0), ..dot(Vec3::X * 3.0) };
        let geometry = geometry(batch(BatchForm::Meshes, vec![BatchedParticle::HIDDEN, half_turn]), AlphaMode::Opaque);
        let corners = geometry.vertices.len() / 8;
        let copy = &geometry.vertices[corners..corners * 2];
        assert!(copy.iter().all(|vertex| (Vec3::from(vertex.position) - Vec3::X * 3.0).abs().abs_diff_eq(Vec3::ONE, 1.0e-4)));
        assert!(copy.iter().all(|vertex| vertex.color == [1.0, 0.5, 0.0, 1.0]));
        assert!(geometry.indices.unwrap().iter().all(|index| *index == 0 || (corners..corners * 2).contains(&(*index as usize))));
    }
}
