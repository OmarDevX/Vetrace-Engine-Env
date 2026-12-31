use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use vetrace_render::{AlphaMode, Material};

/// A [`Material`] in a scene file: everything but its textures, which only live as
/// long as the engine, except for those that have a path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneMaterial {
    pub base_color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub alpha: f32,
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub emissive: [f32; 3],
    pub is_glass: bool,
    pub thin_glass: bool,
    pub ior: f32,
    pub specular_f0: [f32; 3],
    pub double_sided: bool,
    pub normal_scale: f32,
    pub occlusion_strength: f32,
    pub base_color_texture_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal_texture_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metallic_roughness_texture_path: Option<String>,
    pub uv_scale: [f32; 2],
}

impl SceneMaterial {
    pub fn from_material(material: &Material) -> Self {
        Self {
            base_color: material.base_color.to_array(),
            roughness: material.roughness,
            metallic: material.metallic,
            alpha: material.alpha,
            alpha_mode: material.alpha_mode,
            alpha_cutoff: material.alpha_cutoff,
            emissive: material.emissive.to_array(),
            is_glass: material.is_glass,
            thin_glass: material.thin_glass,
            ior: material.ior,
            specular_f0: material.specular_f0.to_array(),
            double_sided: material.double_sided,
            normal_scale: material.normal_scale,
            occlusion_strength: material.occlusion_strength,
            base_color_texture_path: material.base_color_texture_path.clone(),
            normal_texture_path: material.normal_texture_path.clone(),
            metallic_roughness_texture_path: material.metallic_roughness_texture_path.clone(),
            uv_scale: material.uv_scale.to_array(),
        }
    }

    pub fn base_color_vec3(&self) -> Vec3 { Vec3::from_array(self.base_color).clamp(Vec3::ZERO, Vec3::ONE) }

    pub fn to_material(&self) -> Material {
        Material {
            base_color: self.base_color_vec3(),
            roughness: self.roughness,
            metallic: self.metallic,
            alpha: self.alpha,
            alpha_mode: self.alpha_mode,
            alpha_cutoff: self.alpha_cutoff,
            emissive: Vec3::from_array(self.emissive),
            is_glass: self.is_glass,
            thin_glass: self.thin_glass,
            ior: self.ior,
            specular_f0: Vec3::from_array(self.specular_f0),
            double_sided: self.double_sided,
            normal_scale: self.normal_scale,
            occlusion_strength: self.occlusion_strength,
            base_color_texture_path: self.base_color_texture_path.clone(),
            normal_texture_path: self.normal_texture_path.clone(),
            metallic_roughness_texture_path: self.metallic_roughness_texture_path.clone(),
            uv_scale: Vec2::from_array(self.uv_scale).max(Vec2::splat(0.0001)),
            ..Material::default()
        }
    }
}

impl Default for SceneMaterial {
    fn default() -> Self {
        Self { base_color: [0.45, 0.55, 0.70], roughness: 0.75, ..Self::from_material(&Material::default()) }
    }
}
