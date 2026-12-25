use super::*;
use std::sync::Arc;

// Geometry, shadow, and EVSM cache maintenance.

const CPU_GEOMETRY_AGE: u64 = 120;
const CPU_GEOMETRY_MAX_BYTES: usize = 48 * 1024 * 1024;
const CPU_GEOMETRY_MAX_ENTRIES: usize = 4096;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct CpuGeometryKey {
    key: u64,
    mesh: Option<u64>,
    revision: u64,
    shape: u64,
    scale: [u32; 3],
}

#[derive(Clone)]
pub(super) struct PreparedCpuGeometry {
    pub(super) key: u64,
    pub(super) signature: GeometryBufferSignature,
    pub(super) geometry: Arc<IndexedGeometry>,
    pub(super) local_bounds: (Vec3, Vec3),
}

struct CachedCpuGeometry {
    prepared: PreparedCpuGeometry,
    bytes: usize,
    last_used_frame: u64,
}

/// An entity, its mesh and the revision that changes with its pose.
type PoseKey = (u64, Option<u64>, u64);

fn pose_key(object: &RenderObject) -> PoseKey {
    (object.cache_id(), object.mesh.map(|mesh| mesh.0), object.geometry_revision)
}

#[derive(Default)]
pub(in crate::wgpu_window) struct CpuGeometryCache {
    entries: HashMap<CpuGeometryKey, CachedCpuGeometry>,
    bytes: usize,
    /// The latest frame's posed meshes. They are not frozen: a new pose has a
    /// new key, and what the latest frame did not ask for is dropped.
    posed: HashMap<PoseKey, PreparedCpuGeometry>,
}

impl CpuGeometryCache {
    fn prepare(
        &mut self,
        cache_key: Option<CpuGeometryKey>,
        frame: u64,
        build: impl FnOnce() -> Option<PreparedCpuGeometry>,
    ) -> Option<PreparedCpuGeometry> {
        if let Some(saved) = cache_key.and_then(|key| self.entries.get_mut(&key)) {
            saved.last_used_frame = frame;
            return Some(saved.prepared.clone());
        }
        let prepared = build()?;
        let geometry = &prepared.geometry;
        let bytes = geometry.vertices.len() * std::mem::size_of::<GpuVertex>()
            + geometry.indices.as_ref().map_or(0, |indices| indices.len() * std::mem::size_of::<u32>());
        if let Some(key) = cache_key {
            if self.entries.len() < CPU_GEOMETRY_MAX_ENTRIES
                && bytes <= CPU_GEOMETRY_MAX_BYTES.saturating_sub(self.bytes)
            {
                self.entries.insert(key, CachedCpuGeometry {
                    prepared: prepared.clone(), bytes, last_used_frame: frame,
                });
                self.bytes += bytes;
            }
        }
        Some(prepared)
    }

    fn evict(&mut self, frame: u64) {
        self.entries.retain(|_, entry| {
            let keep = frame.wrapping_sub(entry.last_used_frame) <= CPU_GEOMETRY_AGE;
            if !keep { self.bytes -= entry.bytes; }
            keep
        });
    }
}


fn build_cpu_geometry(object: &RenderObject, assets: Option<&RenderAssets>) -> Option<PreparedCpuGeometry> {
    let geometry = {
        profile_scope!("geometry.build");
        object_geometry(object, assets, None)?
    };
    profile_scope!("geometry.bounds");
    let local_bounds = vertex_bounds(&geometry.vertices);
    let signature = geometry_buffer_signature(object, &geometry, None);
    let key = geometry_cache_key(object, None);
    Some(PreparedCpuGeometry { key, signature, geometry: Arc::new(geometry), local_bounds })
}

impl WgpuRenderer {
    /// Poses every skinned mesh and turns every sprite batch of the frame on all
    /// CPU cores, keeping those whose pose has not changed. Everything that draws them afterwards, in
    /// any view and in a scene extension, takes them from here.
    ///
    /// Particle sprites that the GPU builds itself only need this for a scene
    /// extension, if the scene is `traced` by one.
    pub(super) fn pose_skinned_geometry(&mut self, objects: &[RenderObject], assets: Option<&RenderAssets>, traced: bool) {
        use rayon::prelude::*;
        profile_scope!("geometry.pose");
        let mut previous = std::mem::take(&mut self.scene.cpu_geometry_cache.posed);
        let posed = &mut self.scene.cpu_geometry_cache.posed;
        let mut changed = Vec::new();
        for object in objects {
            // Without its mesh asset an object only has a stand-in shape.
            let loaded = object.mesh.is_some_and(|mesh| {
                assets.is_some_and(|assets| assets.meshes.contains_key(&mesh.0))
            });
            let particles = object.particle_batch.as_ref().is_some_and(|batch| traced && batch.ray_traced || !draws_as_sprites(object));
            if !(object.skin.is_some() && loaded || particles) {
                continue;
            }
            match previous.remove(&pose_key(object)) {
                Some(kept) => {
                    posed.insert(pose_key(object), kept);
                }
                None => changed.push(object),
            }
        }
        let built: Vec<_> = changed
            .par_iter()
            .filter_map(|object| Some((pose_key(object), build_cpu_geometry(object, assets)?)))
            .collect();
        posed.extend(built);
    }

    pub(super) fn prepare_cpu_geometry(
        &mut self, object: &RenderObject, assets: Option<&RenderAssets>,
    ) -> Option<PreparedCpuGeometry> {
        let posed = object.skin.is_some() || object.particle_batch.is_some();
        if posed {
            if let Some(posed) = self.scene.cpu_geometry_cache.posed.get(&pose_key(object)) {
                return Some(posed.clone());
            }
        }
        let key = geometry_cache_key(object, None);
        // Skin poses are dynamic. Never freeze them or retain historical CPU
        // copies. A not-yet-loaded mesh may temporarily generate a primitive,
        // so it must not take the authored mesh's cache slot.
        let cacheable = !posed && object.mesh.is_none_or(|mesh| {
            assets.is_some_and(|assets| assets.meshes.contains_key(&mesh.0))
        });
        let identity = cacheable.then(|| CpuGeometryKey {
            key, mesh: object.mesh.map(|mesh| mesh.0), revision: object.geometry_revision,
            shape: shape_signature(object.shape.as_ref()), scale: outline_scale_signature(object, None),
        });
        self.scene.cpu_geometry_cache.prepare(identity, self.scene.scene_cache_frame, || {
            build_cpu_geometry(object, assets)
        })
    }

    pub(super) fn geometry_buffers_for(
        &mut self,
        key: u64,
        signature: GeometryBufferSignature,
        geometry: &IndexedGeometry,
        frame_index: u64,
    ) -> PreparedGeometryBuffers {
        if let Some(entry) = self.scene.geometry_buffer_cache.get_mut(&key) {
            // A new pose changes what is in the buffers but not their size, so
            // write over them: creating buffers for every animated mesh every
            // frame costs far more than the copy.
            let same_layout = entry.signature.mesh_id == signature.mesh_id
                && entry.vertex_count == geometry.vertices.len() as u32
                && entry.index_count == geometry.indices.as_ref().map_or(0, |indices| indices.len() as u32);
            if entry.signature != signature && same_layout {
                profile_scope!("geometry.upload");
                self.core.queue.write_buffer(&entry.vertex_buffer, 0, bytemuck::cast_slice(&geometry.vertices));
                if let (Some(buffer), Some(indices)) = (&entry.index_buffer, &geometry.indices) {
                    if entry.indices != *indices {
                        self.core.queue.write_buffer(buffer, 0, bytemuck::cast_slice(indices));
                        entry.indices.clone_from(indices);
                    }
                }
                entry.signature = signature.clone();
            }
            if entry.signature == signature {
                entry.last_used_frame = frame_index;
                return PreparedGeometryBuffers {
                    vertex_buffer: entry.vertex_buffer.clone(),
                    index_buffer: entry.index_buffer.clone(),
                    vertex_count: entry.vertex_count,
                    index_count: entry.index_count,
                    instance_count: 1,
                };
            }
        }

        profile_scope!("geometry.create_buffers");
        let vertex_buffer = Arc::new(self.core.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vetrace cached indexed geometry vertices"),
            contents: bytemuck::cast_slice(&geometry.vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        }));
        let index_buffer = geometry.indices.as_ref().filter(|indices| !indices.is_empty()).map(|indices| {
            Arc::new(self.core.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("vetrace cached indexed geometry indices"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            }))
        });
        let prepared = PreparedGeometryBuffers {
            vertex_buffer: vertex_buffer.clone(),
            index_buffer: index_buffer.clone(),
            vertex_count: geometry.vertices.len() as u32,
            index_count: geometry.indices.as_ref().map(|indices| indices.len() as u32).unwrap_or(0),
            instance_count: 1,
        };
        self.scene.geometry_buffer_cache.insert(
            key,
            CachedGeometryBuffers {
                signature,
                vertex_buffer,
                index_buffer,
                vertex_count: prepared.vertex_count,
                index_count: prepared.index_count,
                indices: geometry.indices.clone().unwrap_or_default(),
                last_used_frame: frame_index,
            },
        );
        prepared
    }

    pub(super) fn evict_old_geometry_cache_entries(&mut self, frame_index: u64) {
        // Mesh/primitive geometry is stable, so keep it longer than per-frame
        // draw state but still evict despawned/generated geometry eventually.
        let keep_after = frame_index.saturating_sub(600);
        self.scene.geometry_buffer_cache.retain(|_, entry| entry.last_used_frame >= keep_after);
        self.scene.cpu_geometry_cache.evict(frame_index);
        self.scene.sprite_cache.retain(|_, entry| entry.last_used_frame >= frame_index.saturating_sub(120));
    }

    pub(super) fn evict_old_shadow_cache_entries(&mut self, frame_index: u64) {
        // Shadow vertex data shares the indexed geometry cache; only the
        // casters' materials are kept here.
        let keep_after = frame_index.saturating_sub(120);
        self.shadows.shadow_material_cache.retain(|_, entry| entry.last_used_frame >= keep_after);
    }

    pub(super) fn evsm_pass_uniform(direction: [f32; 2], radius_texels: f32, layer: usize, exponent: f32, shadow_map_size: u32) -> EvsmPassUniform {
        // Rgba16Float is widely renderable without optional WGPU features, but it
        // cannot hold exp(12). Clamp the EVSM warp exponent to a half-float-safe
        // range; larger values would overflow and turn the blurred moments into
        // white/light-leaking garbage on many GPUs.
        let safe_exponent = exponent.clamp(1.0, 5.5);
        EvsmPassUniform {
            direction_radius_layer: [direction[0], direction[1], radius_texels.max(0.0), layer as f32],
            exponent_size: [safe_exponent, shadow_map_size.max(1) as f32, 0.0, 0.0],
        }
    }

    pub(super) fn evsm_uniform_buffer(&self, uniform: EvsmPassUniform) -> wgpu::Buffer {
        self.core.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vetrace EVSM pass uniform"),
            contents: bytemuck::bytes_of(&uniform),
            usage: wgpu::BufferUsages::UNIFORM,
        })
    }
}

#[cfg(test)]
mod cpu_geometry_cache_tests {
    use super::*;

    fn identity(revision: u64) -> CpuGeometryKey {
        CpuGeometryKey { key: 7, mesh: Some(9), revision, shape: 0, scale: [0; 3] }
    }

    fn geometry(revision: u64) -> PreparedCpuGeometry {
        PreparedCpuGeometry {
            key: 7,
            signature: GeometryBufferSignature {
                mesh_id: 9, shape_kind: 0, vertex_count: 0, index_count: 3,
                extra: 0, outline_scale: [0; 3], geometry_revision: revision,
            },
            local_bounds: (Vec3::ZERO, Vec3::ONE),
            geometry: Arc::new(IndexedGeometry { vertices: vec![], indices: Some(vec![0, 1, 2]) }),
        }
    }

    #[test]
    fn reuses_static_cpu_geometry_and_local_bounds_until_asset_revision_changes() {
        let mut cache = CpuGeometryCache::default();
        let first = cache.prepare(Some(identity(1)), 1, || Some(geometry(1))).unwrap();
        let same = cache.prepare(Some(identity(1)), 2, || panic!("rebuilt unchanged geometry")).unwrap();
        assert!(Arc::ptr_eq(&first.geometry, &same.geometry));
        assert_eq!(same.local_bounds, first.local_bounds);
        let changed = cache.prepare(Some(identity(2)), 3, || Some(geometry(2))).unwrap();
        assert!(!Arc::ptr_eq(&first.geometry, &changed.geometry));
        assert_eq!(changed.signature.geometry_revision, 2);
    }

    #[test]
    fn uncached_pose_does_not_enter_the_cache_and_old_entries_are_evicted() {
        let mut cache = CpuGeometryCache::default();
        cache.prepare(None, 1, || Some(geometry(1))).unwrap();
        assert!(cache.entries.is_empty());
        cache.prepare(Some(identity(1)), 2, || Some(geometry(1))).unwrap();
        assert_eq!(cache.bytes, 12);
        cache.evict(2 + CPU_GEOMETRY_AGE + 1);
        assert!(cache.entries.is_empty());
        assert_eq!(cache.bytes, 0);
    }
}
