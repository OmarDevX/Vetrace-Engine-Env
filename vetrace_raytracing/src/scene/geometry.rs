use rayon::prelude::*;
use rustc_hash::FxHashMap;
use vetrace_render::extension::{wgpu, SceneGeometry};
use wgpu::util::DeviceExt;

use super::gpu_types::GpuVertex;
use super::objects::triangle_count;

const VERTEX_SIZE: u64 = size_of::<GpuVertex>() as u64;
const INDEX_SIZE: u64 = 4;
/// Frames an unused mesh is kept, few because a shape that changes its size leaves a copy
/// with every frame.
const KEEP_FRAMES: u64 = 60;
/// Triangles that are added in one frame, or a few more. Adding them takes extra memory
/// until the frame is done, so large scenes appear over several.
const TRIANGLES_PER_FRAME: usize = 2_000_000;

/// The same mesh needs separate acceleration structures when it is used with
/// both opaque and alpha-tested materials, because opacity is baked in.
type GeometryKey = (u64, bool);

pub(crate) struct GeometryRequest<'a> {
    pub geometry: &'a SceneGeometry,
    pub non_opaque: bool,
    /// Deforms every frame, so building must be cheap.
    pub dynamic: bool,
}

impl GeometryRequest<'_> {
    fn key(&self) -> GeometryKey { (self.geometry.key, self.non_opaque) }
}

struct Entry {
    revision: u64,
    first_vertex: u32,
    vertex_count: u32,
    /// Deforming meshes keep two poses side by side, so that the previous one
    /// is still there for motion vectors. 1 for everything else.
    poses: u32,
    /// Which of the two holds the current pose.
    pose: u32,
    /// Frame the pose last changed.
    posed: u64,
    first_index: u32,
    index_count: u32,
    /// What the index buffer holds, so that a new pose does not upload it
    /// again. Empty when it has to be written.
    indices: Vec<u32>,
    blas: wgpu::Blas,
    size: wgpu::BlasTriangleGeometrySizeDescriptor,
    last_used: u64,
}

impl Entry {
    fn pose_start(&self, pose: u32) -> u32 { self.first_vertex + pose * self.vertex_count }

    /// Vertices this mesh occupies in the shared buffer.
    fn allocated_vertices(&self) -> u32 { self.vertex_count * self.poses }
}

/// Where a mesh currently is in the shared buffers.
pub(crate) struct MeshLocation<'a> {
    pub first_vertex: u32,
    /// Where the previous frame's pose is; the current one if it did not move.
    pub previous_first_vertex: u32,
    pub first_index: u32,
    pub blas: &'a wgpu::Blas,
}

/// Every mesh packed into one vertex and one index buffer, plus one bottom-level
/// acceleration structure each.
pub(crate) struct GeometryStore {
    entries: FxHashMap<GeometryKey, Entry>,
    vertices: Arena,
    indices: Arena,
    frame: u64,
    /// Entries whose acceleration structure must be (re)built this frame.
    pending: Vec<GeometryKey>,
    warned: bool,
}

/// Bump-allocated GPU buffer, repacked when it runs out.
struct Arena {
    buffer: wgpu::Buffer,
    label: &'static str,
    stride: u64,
    used: u64,
    capacity: u64,
}

impl Arena {
    fn new(device: &wgpu::Device, label: &'static str, stride: u64, capacity: u64) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: capacity * stride,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::BLAS_INPUT
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        Self { buffer, label, stride, used: 0, capacity }
    }

    fn fits(&self, count: u64) -> bool { self.used + count <= self.capacity }

    fn allocate(&mut self, count: u64) -> u32 {
        let first = self.used;
        self.used += count;
        first as u32
    }

    fn write(&self, queue: &wgpu::Queue, first: u32, bytes: &[u8]) {
        queue.write_buffer(&self.buffer, first as u64 * self.stride, bytes);
    }
}

impl GeometryStore {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        Self {
            entries: FxHashMap::default(),
            vertices: Arena::new(device, "vetrace_raytracing vertices", VERTEX_SIZE, 1 << 14),
            indices: Arena::new(device, "vetrace_raytracing indices", INDEX_SIZE, 1 << 16),
            frame: 0,
            pending: Vec::new(),
            warned: false,
        }
    }

    pub(crate) fn vertex_buffer(&self) -> &wgpu::Buffer { &self.vertices.buffer }
    pub(crate) fn index_buffer(&self) -> &wgpu::Buffer { &self.indices.buffer }

    pub(crate) fn lookup(&self, geometry: &SceneGeometry, non_opaque: bool) -> Option<MeshLocation<'_>> {
        self.entries.get(&(geometry.key, non_opaque)).map(|entry| {
            let moved = entry.poses == 2 && entry.posed == self.frame;
            MeshLocation {
                first_vertex: entry.pose_start(entry.pose),
                previous_first_vertex: entry.pose_start(if moved { 1 - entry.pose } else { entry.pose }),
                first_index: entry.first_index,
                blas: &entry.blas,
            }
        })
    }

    /// Uploads new and changed meshes. Returns whether the shared buffers were
    /// replaced, which invalidates bind groups that reference them.
    pub(crate) fn sync(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        requests: &[GeometryRequest<'_>],
    ) -> bool {
        self.frame += 1;
        self.pending.clear();
        let oldest = self.frame.saturating_sub(KEEP_FRAMES);
        self.entries.retain(|_, entry| entry.last_used >= oldest);
        let mut changed: Vec<&GeometryRequest<'_>> = Vec::new();
        let mut added = 0;
        for request in requests {
            let key = request.key();
            match self.entries.get_mut(&key) {
                Some(entry) if entry.last_used == self.frame => continue,
                Some(entry) if entry.revision == request.geometry.revision => entry.last_used = self.frame,
                known => {
                    let new = known.is_none();
                    if new && added >= TRIANGLES_PER_FRAME || changed.iter().any(|other| other.key() == key) { continue; }
                    if new { added += triangle_count(request.geometry); }
                    changed.push(request);
                }
            }
        }
        if changed.is_empty() { return false; }

        // Meshes that kept their size (skinned poses) are overwritten in place.
        let (mut new_vertices, mut new_indices) = (0, 0);
        for request in &changed {
            let (vertex_count, index_count) = counts(request.geometry);
            let same_size = self
                .entries
                .get(&request.key())
                .is_some_and(|entry| {
                    entry.vertex_count == vertex_count
                        && entry.index_count == index_count
                        && entry.poses == poses(request)
                });
            if !same_size {
                self.entries.remove(&request.key());
                new_vertices += vertex_count as u64 * poses(request) as u64;
                new_indices += index_count as u64;
            }
        }
        let mut replaced = false;
        if !self.vertices.fits(new_vertices) || !self.indices.fits(new_indices) {
            let rewritten: Vec<GeometryKey> = changed.iter().map(|request| request.key()).collect();
            replaced = self.repack(device, encoder, &rewritten, new_vertices, new_indices);
        }

        // Converting vertices is most of the work, so every mesh that changed
        // is converted at once across the CPU cores, into one staging buffer:
        // a `write_buffer` per mesh costs far more than the copies.
        let total: usize = changed.iter().map(|request| request.geometry.vertices().len()).sum();
        let mut staged = vec![<GpuVertex as bytemuck::Zeroable>::zeroed(); total];
        {
            profile_scope!("raytracing.convert_vertices");
            let mut rest = staged.as_mut_slice();
            let mut parts = Vec::with_capacity(changed.len());
            for request in &changed {
                let (part, after) = rest.split_at_mut(request.geometry.vertices().len());
                parts.push((part, request.geometry.vertices()));
                rest = after;
            }
            parts.into_par_iter().for_each(|(part, source)| {
                for (vertex, source) in part.iter_mut().zip(source) {
                    *vertex = GpuVertex::from(source);
                }
            });
        }
        profile_scope!("raytracing.write_meshes");
        let staging = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vetrace_raytracing vertex staging"),
            contents: bytemuck::cast_slice(&staged),
            usage: wgpu::BufferUsages::COPY_SRC,
        });
        let mut offset = 0;
        for request in changed {
            let source = (&staging, offset);
            offset += request.geometry.vertices().len() as u64 * VERTEX_SIZE;
            self.upload(device, queue, encoder, request, source);
        }
        replaced
    }

    /// Moves live meshes into larger buffers.
    fn repack(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        rewritten: &[GeometryKey],
        new_vertices: u64,
        new_indices: u64,
    ) -> bool {
        let live = |count: fn(&Entry) -> u32| self.entries.values().map(|entry| count(entry) as u64).sum::<u64>();
        let limit = device.limits().max_storage_buffer_binding_size;
        let grown = |needed: u64, stride: u64, minimum: u64| {
            (needed + needed / 2).max(minimum).min(limit / stride).max(1)
        };
        let vertex_capacity = grown(live(Entry::allocated_vertices) + new_vertices, VERTEX_SIZE, self.vertices.capacity);
        let index_capacity = grown(live(|e| e.index_count) + new_indices, INDEX_SIZE, self.indices.capacity);
        let mut vertices = Arena::new(device, self.vertices.label, VERTEX_SIZE, vertex_capacity);
        let mut indices = Arena::new(device, self.indices.label, INDEX_SIZE, index_capacity);
        for (key, entry) in &mut self.entries {
            let first_vertex = vertices.allocate(entry.allocated_vertices() as u64);
            let first_index = indices.allocate(entry.index_count as u64);
            // Rewritten meshes get their new contents from an upload, and
            // their indices with a `write_buffer` that runs before this
            // encoder; copying them here would undo that.
            let kept = !rewritten.contains(key);
            // A rewritten mesh is not copied, so its indices are written again.
            if !kept { entry.indices.clear(); }
            if kept {
                let count = entry.allocated_vertices();
                copy_range(encoder, &self.vertices, entry.first_vertex, &vertices, first_vertex, count);
                copy_range(encoder, &self.indices, entry.first_index, &indices, first_index, entry.index_count);
            } else if entry.poses == 2 {
                // The pose about to become the previous one still has to move.
                // The upload writes the other half, so the two do not collide.
                let offset = entry.pose * entry.vertex_count;
                let (from, to) = (entry.first_vertex + offset, first_vertex + offset);
                copy_range(encoder, &self.vertices, from, &vertices, to, entry.vertex_count);
            }
            entry.first_vertex = first_vertex;
            entry.first_index = first_index;
        }
        self.vertices = vertices;
        self.indices = indices;
        true
    }

    /// Places one mesh and records the copy of its vertices out of `staging`.
    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        request: &GeometryRequest<'_>,
        (staging, offset): (&wgpu::Buffer, u64),
    ) {
        let key = request.key();
        let (vertex_count, index_count) = counts(request.geometry);
        let new = !self.entries.contains_key(&key);
        if new {
            let limits = device.limits();
            let allocated = vertex_count as u64 * poses(request) as u64;
            let too_large = !self.vertices.fits(allocated)
                || !self.indices.fits(index_count as u64)
                || index_count / 3 > limits.max_blas_primitive_count;
            if too_large {
                if !std::mem::replace(&mut self.warned, true) {
                    eprintln!("vetrace_raytracing: the scene's meshes exceed this GPU's buffer limits; some are not ray traced");
                }
                return;
            }
            let entry = create_entry(
                device,
                request,
                self.vertices.allocate(allocated),
                self.indices.allocate(index_count as u64),
            );
            self.entries.insert(key, entry);
        }
        let Some(entry) = self.entries.get_mut(&key) else { return; };
        entry.revision = request.geometry.revision;
        entry.last_used = self.frame;
        if !new && entry.poses == 2 {
            entry.pose = 1 - entry.pose;
            entry.posed = self.frame;
        }
        // A new mesh has no earlier pose, so both halves start out the same.
        let written = if new { 0..entry.poses } else { entry.pose..entry.pose + 1 };
        for pose in written {
            let target = entry.pose_start(pose) as u64 * VERTEX_SIZE;
            let size = vertex_count as u64 * VERTEX_SIZE;
            encoder.copy_buffer_to_buffer(staging, offset, &self.vertices.buffer, target, size);
        }
        match request.geometry.indices() {
            Some(indices) => {
                let indices = &indices[..index_count as usize];
                if entry.indices != indices {
                    self.indices.write(queue, entry.first_index, bytemuck::cast_slice(indices));
                    entry.indices = indices.to_vec();
                }
            }
            None if entry.indices.len() != index_count as usize => {
                let sequence: Vec<u32> = (0..index_count).collect();
                self.indices.write(queue, entry.first_index, bytemuck::cast_slice(&sequence));
                entry.indices = sequence;
            }
            None => {}
        }
        self.pending.push(key);
    }

    /// Builds pending bottom-level structures together with the scene's
    /// top-level one, letting wgpu order them.
    pub(crate) fn build(&mut self, encoder: &mut wgpu::CommandEncoder, tlas: &wgpu::Tlas) {
        let builds: Vec<wgpu::BlasBuildEntry<'_>> = self
            .pending
            .iter()
            .filter_map(|key| self.entries.get(key))
            .map(|entry| wgpu::BlasBuildEntry {
                blas: &entry.blas,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                    size: &entry.size,
                    vertex_buffer: &self.vertices.buffer,
                    first_vertex: entry.pose_start(entry.pose),
                    vertex_stride: VERTEX_SIZE,
                    index_buffer: Some(&self.indices.buffer),
                    first_index: Some(entry.first_index),
                    transform_buffer: None,
                    transform_buffer_offset: None,
                }]),
            })
            .collect();
        encoder.build_acceleration_structures(builds.iter(), std::iter::once(tlas));
        drop(builds);
        self.pending.clear();
    }
}

fn counts(geometry: &SceneGeometry) -> (u32, u32) {
    (geometry.vertices().len() as u32, triangle_count(geometry) as u32 * 3)
}

fn poses(request: &GeometryRequest<'_>) -> u32 { if request.dynamic { 2 } else { 1 } }

fn create_entry(device: &wgpu::Device, request: &GeometryRequest<'_>, first_vertex: u32, first_index: u32) -> Entry {
    let (vertex_count, index_count) = counts(request.geometry);
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count,
        index_format: Some(wgpu::IndexFormat::Uint32),
        index_count: Some(index_count),
        flags: if request.non_opaque {
            // Candidate hits must be reported once each, since shadow rays
            // multiply up the opacity of everything they cross.
            wgpu::AccelerationStructureGeometryFlags::NO_DUPLICATE_ANY_HIT_INVOCATION
        } else {
            wgpu::AccelerationStructureGeometryFlags::OPAQUE
        },
    };
    let blas = device.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: Some("vetrace_raytracing mesh"),
            flags: if request.dynamic {
                wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD
            } else {
                wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE
            },
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size.clone()] },
    );
    Entry {
        revision: 0,
        first_vertex,
        vertex_count,
        poses: poses(request),
        pose: 0,
        posed: 0,
        first_index,
        index_count,
        indices: Vec::new(),
        blas,
        size,
        last_used: 0,
    }
}

fn copy_range(encoder: &mut wgpu::CommandEncoder, from: &Arena, from_first: u32, to: &Arena, to_first: u32, count: u32) {
    if count == 0 { return; }
    encoder.copy_buffer_to_buffer(
        &from.buffer,
        from_first as u64 * from.stride,
        &to.buffer,
        to_first as u64 * to.stride,
        count as u64 * from.stride,
    );
}
