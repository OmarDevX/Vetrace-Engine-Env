//! Wavefront OBJ files, with the materials of their MTL file.

use std::path::Path;

use anyhow::{Context, Result};
use glam::{Vec2, Vec3, Vec4};
use vetrace_core::{Actor, Engine, Transform};

use crate::components::{AlphaMode, Material, MaterialHandle, MeshHandle, Renderable, TextureHandle};
use crate::gltf_loader::{generate_normals, generate_tangents, render_assets_mut};
use crate::resources::{MeshAsset, MeshVertex, TextureAsset};

/// An OBJ file that was read, as its named parts.
pub(crate) struct ObjFile(Vec<(String, MeshHandle, MaterialHandle)>);

impl ObjFile {
    pub fn read(engine: &mut Engine, path: &Path) -> Result<Self> {
        let (parts, materials) = tobj::load_obj(path, &tobj::GPU_LOAD_OPTIONS).context("read OBJ")?;
        let folder = path.parent().unwrap_or(Path::new(""));
        let materials = materials.unwrap_or_else(|error| {
            eprintln!("vetrace_render: `{}` has no materials: {error}", path.display());
            Vec::new()
        });
        let materials: Vec<_> = materials.iter().map(|material| import_material(engine, folder, material)).collect();
        let plain = render_assets_mut(engine).insert_material(Material { roughness: 0.8, ..Material::default() });

        let parts = parts.into_iter().filter(|part| !part.mesh.indices.is_empty()).map(|part| {
            let material = part.mesh.material_id.and_then(|id| materials.get(id).copied()).unwrap_or(plain);
            let mesh = render_assets_mut(engine).insert_mesh(import_mesh(&part.name, &part.mesh));
            (part.name, mesh, material)
        });
        Ok(Self(parts.collect()))
    }

    pub fn spawn(&self, engine: &mut Engine, parent: Actor) {
        for (name, mesh, material) in &self.0 {
            let renderable = Renderable { mesh: Some(*mesh), material: Some(*material), visible: true };
            let part = engine.spawn_actor(name.clone()).with(Transform::default()).with(renderable).build();
            let _ = part.set_parent(engine, parent);
        }
        vetrace_core::propagate_global_transforms(engine);
    }
}

fn import_mesh(name: &str, mesh: &tobj::Mesh) -> MeshAsset {
    let positions: Vec<Vec3> = mesh.positions.chunks_exact(3).map(Vec3::from_slice).collect();
    let mut normals: Vec<Vec3> = mesh.normals.chunks_exact(3).map(Vec3::from_slice).collect();
    if normals.len() != positions.len() { normals = generate_normals(&positions, &mesh.indices); }
    // OBJ counts from the bottom of a picture.
    let mut uvs: Vec<Vec2> = mesh.texcoords.chunks_exact(2).map(|uv| Vec2::new(uv[0], 1.0 - uv[1])).collect();
    uvs.resize(positions.len(), Vec2::ZERO);
    let tangents = generate_tangents(&positions, &normals, &uvs, &mesh.indices);
    let vertices = (0..positions.len()).map(|i| MeshVertex {
        position: positions[i],
        normal: normals[i],
        uv: uvs[i],
        tangent: tangents[i],
        color: Vec4::ONE,
        ..MeshVertex::default()
    });
    MeshAsset { name: name.to_owned(), vertices: vertices.collect(), indices: mesh.indices.clone(), revision: 0 }
}

fn import_material(engine: &mut Engine, folder: &Path, source: &tobj::Material) -> MaterialHandle {
    let base_color_texture = import_texture(engine, folder, &source.diffuse_texture, true, |_| true);
    // Older files have heights there, which are gray.
    let is_normal_map = |picture: &image::RgbaImage| picture.pixels().any(|pixel| pixel[0] != pixel[2]);
    let normal_texture = import_texture(engine, folder, &source.normal_texture, false, is_normal_map);
    let number = |name: &str| source.unknown_param.get(name)?.parse::<f32>().ok();
    let alpha = source.dissolve.unwrap_or(1.0).clamp(0.0, 1.0);
    let material = Material {
        // Exporters leave the color black below a picture.
        base_color: match source.diffuse.map(Vec3::from_array) {
            Some(color) if base_color_texture.is_none() || color != Vec3::ZERO => color,
            _ => Vec3::ONE,
        },
        base_color_texture,
        normal_texture,
        emissive: source.emissive.map_or(Vec3::ZERO, Vec3::from_array),
        // Or that of the Blinn-Phong highlight with the same size.
        roughness: number("Pr").unwrap_or_else(|| (2.0 / (source.shininess.unwrap_or(30.0).max(0.0) + 2.0)).powf(0.25)).clamp(0.04, 1.0),
        metallic: number("Pm").unwrap_or(0.0).clamp(0.0, 1.0),
        ior: source.optical_density.unwrap_or(1.5).max(1.0),
        alpha,
        alpha_mode: if alpha < 1.0 { AlphaMode::Blend } else { AlphaMode::Opaque },
        ..Material::default()
    };
    render_assets_mut(engine).insert_material(material)
}

fn import_texture(engine: &mut Engine, folder: &Path, name: &Option<String>, srgb: bool, wanted: impl Fn(&image::RgbaImage) -> bool) -> Option<TextureHandle> {
    let name = name.as_ref()?.replace('\\', "/");
    // As in `-bm 1.0 bricks.png`.
    let file = if name.starts_with('-') { name.rsplit(' ').next()? } else { &name };
    let path = folder.join(file);
    let picture = match image::open(&path) {
        Ok(picture) => picture.to_rgba8(),
        Err(error) => {
            eprintln!("vetrace_render: could not load `{}`: {error}", path.display());
            return None;
        }
    };
    if !wanted(&picture) { return None; }
    let (width, height) = picture.dimensions();
    let texture = TextureAsset { name: file.to_owned(), width, height, rgba8: picture.into_raw(), ..TextureAsset::default() }.compressed(srgb);
    Some(render_assets_mut(engine).insert_texture(texture))
}
