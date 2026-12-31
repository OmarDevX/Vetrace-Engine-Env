use super::*;

/// Opacity of imported glass in renderers that blend it instead of tracing it.
const BLENDED_GLASS_ALPHA: f32 = 0.35;

pub(crate) fn import_materials(
    engine: &mut Engine,
    document: &gltf::Document,
    buffers: &[gltf::buffer::Data],
    texture_handles: &[Option<TextureHandle>],
) -> Vec<MaterialHandle> {
    let mut handles = Vec::new();
    for material in document.materials() {
        let mut imported = material_from_gltf(&material, texture_handles);
        if is_glass(&material) {
            imported.is_glass = true;
            imported.thin_glass = !is_solid(&material, document, buffers);
            imported.alpha_mode = AlphaMode::Blend;
            imported.alpha = imported.alpha.min(BLENDED_GLASS_ALPHA);
        }
        if !UvMapping::shared_by_all_textures(&material) {
            eprintln!(
                "vetrace_render: glTF material '{}' places its textures differently from each other; all of them follow the first one",
                material.name().unwrap_or("unnamed")
            );
        }
        let handle = render_assets_mut(engine).insert_material(imported);
        handles.push(handle);
    }
    handles
}

/// `Material` is glass or it isn't, so partly transmissive materials stay opaque.
fn is_glass(material: &gltf::Material) -> bool {
    let pbr = material.pbr_metallic_roughness();
    let metal = pbr.metallic_factor() >= 0.5 && pbr.metallic_roughness_texture().is_none();
    !metal
        && material.transmission().is_some_and(|transmission| {
            transmission.transmission_factor() >= 0.5 && transmission.transmission_texture().is_none()
        })
}

/// glTF calls glass without a thickness thin. Exporters rarely write one, so
/// closed shapes such as a glass ball count as solid too.
fn is_solid(material: &gltf::Material, document: &gltf::Document, buffers: &[gltf::buffer::Data]) -> bool {
    if material.volume().is_some_and(|volume| volume.thickness_factor() > 0.0) { return true; }
    document
        .meshes()
        .flat_map(|mesh| mesh.primitives())
        .filter(|primitive| primitive.material().index() == material.index())
        .all(|primitive| encloses_volume(&primitive, buffers))
}

fn material_from_gltf(material: &gltf::Material, texture_handles: &[Option<TextureHandle>]) -> Material {
    let pbr = material.pbr_metallic_roughness();
    let base = pbr.base_color_factor();
    let emissive = material.emissive_factor();
    let alpha_mode = match material.alpha_mode() {
        gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
        gltf::material::AlphaMode::Mask => AlphaMode::Mask,
        gltf::material::AlphaMode::Blend => AlphaMode::Blend,
    };
    let alpha = match alpha_mode {
        AlphaMode::Opaque => 1.0,
        AlphaMode::Mask | AlphaMode::Blend | AlphaMode::Additive => base[3].clamp(0.0, 1.0),
    };
    let base_color_texture = pbr
        .base_color_texture()
        .map(|info| info.texture().source().index())
        .and_then(|index| texture_handles.get(index).copied().flatten());
    let metallic_roughness_texture = pbr
        .metallic_roughness_texture()
        .map(|info| info.texture().source().index())
        .and_then(|index| texture_handles.get(index).copied().flatten());
    let normal_info = material.normal_texture();
    let normal_texture = normal_info
        .as_ref()
        .map(|info| info.texture().source().index())
        .and_then(|index| texture_handles.get(index).copied().flatten());
    let occlusion_info = material.occlusion_texture();
    let occlusion_texture = occlusion_info
        .as_ref()
        .map(|info| info.texture().source().index())
        .and_then(|index| texture_handles.get(index).copied().flatten());
    let baked_rgb_ao = occlusion_texture.is_some()
        && occlusion_info.as_ref().is_some_and(|info| info.tex_coord() == 1)
        && material.extras().as_ref()
            .and_then(|extras| serde_json::from_str::<serde_json::Value>(extras.get()).ok())
            .and_then(|extras| extras.get("vetrace_baked_rgb_ao").and_then(serde_json::Value::as_bool))
            .unwrap_or(false);
    let emissive_texture = material
        .emissive_texture()
        .map(|info| info.texture().source().index())
        .and_then(|index| texture_handles.get(index).copied().flatten());

    Material {
        base_color: Vec3::new(base[0], base[1], base[2]),
        base_color_texture,
        base_color_texture_path: None,
        uv_scale: Vec2::ONE,
        normal_texture,
        normal_texture_path: None,
        metallic_roughness_texture,
        metallic_roughness_texture_path: None,
        occlusion_texture,
        baked_rgb_ao,
        emissive_texture,
        emissive: Vec3::from_array(emissive) * material.emissive_strength().unwrap_or(1.0).max(0.0),
        roughness: pbr.roughness_factor().clamp(0.04, 1.0),
        metallic: pbr.metallic_factor().clamp(0.0, 1.0),
        alpha,
        alpha_mode,
        alpha_cutoff: material.alpha_cutoff().unwrap_or(0.5).clamp(0.0, 1.0),
        double_sided: material.double_sided(),
        normal_scale: normal_info.map(|info| info.scale()).unwrap_or(1.0).max(0.0),
        occlusion_strength: occlusion_info.map(|info| info.strength()).unwrap_or(1.0).clamp(0.0, 1.0),
        is_glass: false,
        thin_glass: false,
        specular_f0: Vec3::splat(0.04),
        ior: material.ior().unwrap_or(1.5).max(1.0),
    }
}
