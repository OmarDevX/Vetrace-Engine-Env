use super::*;

pub(crate) fn mesh_asset_from_primitive(
    name: &str,
    primitive: &gltf::Primitive<'_>,
    buffers: &[gltf::buffer::Data],
    generate_missing_normals: bool,
) -> Result<MeshAsset> {
    let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| &**data));
    let positions: Vec<Vec3> = reader
        .read_positions()
        .context("glTF primitive is missing POSITION attribute")?
        .map(Vec3::from_array)
        .collect();

    if positions.is_empty() {
        return Ok(MeshAsset { name: name.to_string(), vertices: Vec::new(), indices: Vec::new(), revision: 0 });
    }

    let indices: Vec<u32> = reader
        .read_indices()
        .map(|indices| indices.into_u32().collect())
        .unwrap_or_else(|| (0..positions.len() as u32).collect());

    let mut normals: Vec<Vec3> = reader
        .read_normals()
        .map(|normals| normals.map(Vec3::from_array).collect())
        .unwrap_or_default();
    if normals.len() != positions.len() {
        normals = if generate_missing_normals {
            generate_normals(&positions, &indices)
        } else {
            vec![Vec3::Y; positions.len()]
        };
    }

    let mapping = UvMapping::of_material(&primitive.material());
    let texcoords: Vec<Vec2> = reader
        .read_tex_coords(mapping.set)
        .or_else(|| reader.read_tex_coords(0))
        .map(|uvs| uvs.into_f32().map(|uv| mapping.apply(Vec2::from_array(uv))).collect())
        .unwrap_or_else(|| vec![Vec2::ZERO; positions.len()]);

    let lightmap_texcoords: Vec<Vec2> = reader
        .read_tex_coords(1)
        .map(|uvs| uvs.into_f32().map(Vec2::from_array).collect())
        .unwrap_or_else(|| vec![Vec2::ZERO; positions.len()]);

    let mut tangents: Vec<Vec4> = reader
        .read_tangents()
        .map(|tangents| tangents.map(Vec4::from_array).collect())
        .unwrap_or_default();
    if tangents.len() != positions.len() || mapping.turns_tangents() {
        tangents = generate_tangents(&positions, &normals, &texcoords, &indices);
    }

    let colors: Vec<Vec4> = reader
        .read_colors(0)
        .map(|colors| colors.into_rgba_f32().map(Vec4::from_array).collect())
        .unwrap_or_else(|| vec![Vec4::ONE; positions.len()]);

    let joint_indices: Vec<[u16; 4]> = reader
        .read_joints(0)
        .map(|joints| joints.into_u16().collect())
        .unwrap_or_else(|| vec![[0; 4]; positions.len()]);

    let joint_weights: Vec<[f32; 4]> = reader
        .read_weights(0)
        .map(|weights| weights.into_f32().collect())
        .unwrap_or_else(|| vec![[0.0; 4]; positions.len()]);

    let mut vertices = Vec::with_capacity(positions.len());
    for index in 0..positions.len() {
        vertices.push(MeshVertex {
            position: positions[index],
            normal: normals.get(index).copied().unwrap_or(Vec3::Y).normalize_or_zero(),
            uv: texcoords.get(index).copied().unwrap_or(Vec2::ZERO),
            lightmap_uv: lightmap_texcoords.get(index).copied().unwrap_or(Vec2::ZERO),
            tangent: tangents.get(index).copied().unwrap_or(Vec4::new(1.0, 0.0, 0.0, 1.0)),
            color: colors.get(index).copied().unwrap_or(Vec4::ONE),
            joints: joint_indices.get(index).copied().unwrap_or([0; 4]),
            weights: joint_weights.get(index).copied().unwrap_or([0.0; 4]),
        });
    }

    let (vertices, indices) = drop_unused_vertices(vertices, indices);
    Ok(MeshAsset { name: name.to_string(), vertices, indices, revision: 0 })
}

/// Where a material's textures sit on its meshes: the UV set they read and their
/// `KHR_texture_transform`. It is applied to the mesh's own coordinates, so no
/// renderer needs to know about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct UvMapping {
    set: u32,
    offset: Vec2,
    rotation: f32,
    scale: Vec2,
}

impl UvMapping {
    const PLAIN: Self = Self { set: 0, offset: Vec2::ZERO, rotation: 0.0, scale: Vec2::ONE };

    fn of_texture(info: &gltf::texture::Info<'_>) -> Self {
        let set = info.tex_coord();
        info.texture_transform().map_or(Self { set, ..Self::PLAIN }, |transform| Self {
            set: transform.tex_coord().unwrap_or(set),
            offset: transform.offset().into(),
            rotation: transform.rotation(),
            scale: transform.scale().into(),
        })
    }

    fn of_textures(material: &gltf::Material<'_>) -> impl Iterator<Item = Self> {
        let pbr = material.pbr_metallic_roughness();
        [pbr.base_color_texture(), pbr.metallic_roughness_texture(), material.emissive_texture()]
            .into_iter()
            .flatten()
            .map(|info| Self::of_texture(&info))
    }

    fn of_material(material: &gltf::Material<'_>) -> Self {
        Self::of_textures(material).next().unwrap_or(Self::PLAIN)
    }

    /// A mesh has room for one mapping besides its lightmap.
    pub(crate) fn shared_by_all_textures(material: &gltf::Material<'_>) -> bool {
        let first = Self::of_material(material);
        Self::of_textures(material).all(|mapping| mapping == first)
    }

    fn apply(&self, uv: Vec2) -> Vec2 {
        let (sin, cos) = self.rotation.sin_cos();
        let uv = uv * self.scale;
        // Counter-clockwise as seen on the image, whose V axis points down.
        self.offset + Vec2::new(cos * uv.x + sin * uv.y, cos * uv.y - sin * uv.x)
    }

    /// Tangents follow the U direction, so turned or mirrored ones are rebuilt.
    fn turns_tangents(&self) -> bool { self.rotation != 0.0 || self.scale.min_element() < 0.0 }
}

/// Whether a primitive is a closed shape with an inside.
pub(crate) fn encloses_volume(primitive: &gltf::Primitive<'_>, buffers: &[gltf::buffer::Data]) -> bool {
    let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| &**data));
    let Some(positions) = reader.read_positions() else { return false; };
    let positions: Vec<Vec3> = positions.map(Vec3::from_array).collect();
    let indices: Vec<u32> = reader
        .read_indices()
        .map_or_else(|| (0..positions.len() as u32).collect(), |indices| indices.into_u32().collect());
    is_closed(&positions, &indices)
}

fn is_closed(positions: &[Vec3], indices: &[u32]) -> bool {
    let min = positions.iter().copied().reduce(Vec3::min).unwrap_or(Vec3::ZERO);
    let max = positions.iter().copied().reduce(Vec3::max).unwrap_or(Vec3::ZERO);
    let size = (max - min).length();
    if !size.is_finite() || size <= 0.0 { return false; }
    // Hard edges and UV seams repeat vertices, so compare places, not indices.
    let place = |index: u32| {
        positions.get(index as usize).map(|p| ((*p - min) / size * 1.0e5).round().as_ivec3().to_array())
    };
    let mut volume = 0.0;
    let mut edges = HashMap::<[[i32; 3]; 2], i32>::new();
    for triangle in indices.chunks_exact(3) {
        let (Some(a), Some(b), Some(c)) = (place(triangle[0]), place(triangle[1]), place(triangle[2])) else {
            return false;
        };
        if a == b || b == c || c == a { continue; }
        for [from, to] in [[a, b], [b, c], [c, a]] {
            // Neighbours of a closed surface walk their shared edge in opposite directions.
            if from < to { *edges.entry([from, to]).or_default() += 1; } else { *edges.entry([to, from]).or_default() -= 1; }
        }
        let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(|index| (positions[index as usize] - min) / size);
        volume += a.dot(b.cross(c)) / 6.0;
    }
    volume.abs() > 1.0e-6 && edges.values().all(|balance| *balance == 0)
}

// Primitives of one model often share a vertex list, each indexing its own part
// of it. Everything downstream (skinning above all) works per vertex, so keep
// only the ones this primitive uses, in their original order.
fn drop_unused_vertices(vertices: Vec<MeshVertex>, mut indices: Vec<u32>) -> (Vec<MeshVertex>, Vec<u32>) {
    let mut used = vec![false; vertices.len()];
    for &index in &indices {
        // Leave a broken primitive as it is; drawing rejects it.
        let Some(flag) = used.get_mut(index as usize) else { return (vertices, indices); };
        *flag = true;
    }
    if used.iter().all(|&flag| flag) { return (vertices, indices); }
    let mut remap = vec![0_u32; vertices.len()];
    let mut kept = Vec::new();
    for (index, vertex) in vertices.into_iter().enumerate() {
        if used[index] {
            remap[index] = kept.len() as u32;
            kept.push(vertex);
        }
    }
    for index in &mut indices { *index = remap[*index as usize]; }
    (kept, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: f32) -> MeshVertex {
        MeshVertex {
            position: Vec3::new(x, 0.0, 0.0), normal: Vec3::Y, uv: Vec2::ZERO, lightmap_uv: Vec2::ZERO,
            tangent: Vec4::X, color: Vec4::ONE, joints: [0; 4], weights: [0.0; 4],
        }
    }

    #[test]
    fn a_primitive_keeps_only_the_vertices_it_indexes() {
        let shared = (0..6).map(|i| vertex(i as f32)).collect();
        let (vertices, indices) = drop_unused_vertices(shared, vec![5, 1, 3, 1]);
        assert_eq!(vertices.iter().map(|v| v.position.x).collect::<Vec<_>>(), [1.0, 3.0, 5.0]);
        assert_eq!(indices, [2, 0, 1, 0]);
    }

    #[test]
    fn a_broken_index_leaves_the_primitive_alone() {
        let (vertices, indices) = drop_unused_vertices(vec![vertex(0.0), vertex(1.0)], vec![0, 7]);
        assert_eq!((vertices.len(), indices), (2, vec![0, 7]));
    }
}

pub(crate) fn generate_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let Some(a) = positions.get(tri[0] as usize).copied() else { continue; };
        let Some(b) = positions.get(tri[1] as usize).copied() else { continue; };
        let Some(c) = positions.get(tri[2] as usize).copied() else { continue; };
        let face = (b - a).cross(c - a).normalize_or_zero();
        if face.length_squared() <= 1.0e-8 { continue; }
        for index in tri {
            if let Some(normal) = normals.get_mut(*index as usize) {
                *normal += face;
            }
        }
    }

    for normal in &mut normals {
        *normal = if normal.length_squared() > 1.0e-8 { normal.normalize() } else { Vec3::Y };
    }
    normals
}

pub(crate) fn generate_tangents(positions: &[Vec3], normals: &[Vec3], texcoords: &[Vec2], indices: &[u32]) -> Vec<Vec4> {
    if positions.is_empty() || texcoords.len() != positions.len() || normals.len() != positions.len() {
        return vec![Vec4::new(1.0, 0.0, 0.0, 1.0); positions.len()];
    }

    let mut tan1 = vec![Vec3::ZERO; positions.len()];
    let mut tan2 = vec![Vec3::ZERO; positions.len()];

    for tri in indices.chunks_exact(3) {
        let i1 = tri[0] as usize;
        let i2 = tri[1] as usize;
        let i3 = tri[2] as usize;
        let (Some(p1), Some(p2), Some(p3)) = (positions.get(i1), positions.get(i2), positions.get(i3)) else { continue; };
        let (Some(w1), Some(w2), Some(w3)) = (texcoords.get(i1), texcoords.get(i2), texcoords.get(i3)) else { continue; };

        let x1 = p2.x - p1.x;
        let x2 = p3.x - p1.x;
        let y1 = p2.y - p1.y;
        let y2 = p3.y - p1.y;
        let z1 = p2.z - p1.z;
        let z2 = p3.z - p1.z;
        let s1 = w2.x - w1.x;
        let s2 = w3.x - w1.x;
        let t1 = w2.y - w1.y;
        let t2 = w3.y - w1.y;
        let denom = s1 * t2 - s2 * t1;
        if denom.abs() <= 1.0e-8 { continue; }
        let r = 1.0 / denom;
        let sdir = Vec3::new((t2 * x1 - t1 * x2) * r, (t2 * y1 - t1 * y2) * r, (t2 * z1 - t1 * z2) * r);
        let tdir = Vec3::new((s1 * x2 - s2 * x1) * r, (s1 * y2 - s2 * y1) * r, (s1 * z2 - s2 * z1) * r);

        for i in [i1, i2, i3] {
            if let Some(t) = tan1.get_mut(i) { *t += sdir; }
            if let Some(t) = tan2.get_mut(i) { *t += tdir; }
        }
    }

    let mut out = Vec::with_capacity(positions.len());
    for i in 0..positions.len() {
        let n = normals.get(i).copied().unwrap_or(Vec3::Y).normalize_or_zero();
        let t = tan1.get(i).copied().unwrap_or(Vec3::X);
        let tangent = (t - n * n.dot(t)).normalize_or_zero();
        if tangent.length_squared() <= 1.0e-8 {
            out.push(Vec4::new(1.0, 0.0, 0.0, 1.0));
            continue;
        }
        let handedness = if n.cross(t).dot(tan2.get(i).copied().unwrap_or(Vec3::Y)) < 0.0 { -1.0 } else { 1.0 };
        out.push(Vec4::new(tangent.x, tangent.y, tangent.z, handedness));
    }
    out
}
