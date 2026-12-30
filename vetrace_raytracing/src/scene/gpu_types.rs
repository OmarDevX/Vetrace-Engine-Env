use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use vetrace_render::extension::SceneVertex;

// Layouts shared with `shaders/path_trace.wgsl` and `shaders/resolve.wgsl`.

pub(crate) const FLAG_DOUBLE_SIDED: u32 = 1;
pub(crate) const FLAG_GLASS: u32 = 2;
pub(crate) const FLAG_THIN: u32 = 4;
pub(crate) const FLAG_ALPHA_MASK: u32 = 8;
pub(crate) const FLAG_ALPHA_BLEND: u32 = 16;
pub(crate) const FLAG_BILLBOARD: u32 = 32;
pub(crate) const FLAG_TINTED_GLOW: u32 = 64;
/// Photons carry the light that it bends or mirrors.
pub(crate) const FLAG_CAUSTIC: u32 = 128;
/// A negative scale turned it inside out.
pub(crate) const FLAG_FLIPPED: u32 = 256;

pub(crate) const LIGHT_DIRECTIONAL: u32 = 0;
pub(crate) const LIGHT_POINT: u32 = 1;
pub(crate) const LIGHT_SPOT: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuGlobals {
    pub inverse_view_proj: [[f32; 4]; 4],
    pub view_proj: [[f32; 4]; 4],
    pub camera_position: [f32; 4],
    pub background: [f32; 4],
    pub environment: [f32; 4],
    pub fog: [f32; 4],
    pub fog_sun_direction: [f32; 4],
    pub fog_sun_color: [f32; 4],
    pub sun_direction: [f32; 4],
    pub sun_radiance: [f32; 4],
    pub size: [u32; 2],
    pub sample_index: u32,
    pub samples_per_frame: u32,
    pub max_bounces: u32,
    pub light_count: u32,
    pub emissive_count: u32,
    pub seed: u32,
    pub sun_radius: f32,
    pub light_radius: f32,
    pub clamp_indirect: f32,
    pub environment_draw_sky: u32,
    pub previous_view_proj: [[f32; 4]; 4],
    pub previous_camera: [f32; 3],
    pub moved_lights: u32,
    pub jitter: [f32; 2],
    /// 1 for the denoiser, 2 for DLSS.
    pub fixed_jitter: u32,
    pub beam_count: u32,
    pub caustic_cell_angle: f32,
    pub caustic_cell_size: f32,
    pub caustic_kept: f32,
    pub caustic_scale: f32,
    pub pixel_angle: f32,
    pub light_cell_angle: f32,
    pub light_kept: f32,
    pub photons_per_cell: f32,
    pub lens_right: [f32; 4],
    pub lens_up: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct GpuMotion {
    /// Rows of the previous object-to-world matrix.
    pub previous_object_to_world: [f32; 12],
    pub previous_first_vertex: u32,
    pub object_id: u32,
    /// Whether the transform or pose differs from the previous frame's.
    pub moved: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuInstance {
    pub base_color: [f32; 3],
    pub alpha: f32,
    pub emissive: [f32; 3],
    pub roughness: f32,
    pub uv_scale: [f32; 2],
    pub metallic: f32,
    pub normal_scale: f32,
    pub first_vertex: u32,
    pub first_index: u32,
    pub flags: u32,
    pub alpha_cutoff: f32,
    pub base_texture: i32,
    pub normal_texture: i32,
    pub metallic_roughness_texture: i32,
    pub emissive_texture: i32,
    pub ior: f32,
    pub light_pdf: f32,
    pub _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuVertex {
    pub position: [f32; 3],
    pub normal: u32,
    pub uv: [f32; 2],
    pub tangent: u32,
    pub color: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuLight {
    pub position: [f32; 3],
    pub kind: u32,
    pub radiance: [f32; 3],
    pub range: f32,
    pub direction: [f32; 3],
    pub cos_inner: f32,
    pub cos_outer: f32,
    pub casts_shadows: u32,
    pub _pad: [f32; 2],
}

/// `Beam` in `caustics.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuBeam {
    pub center: [f32; 3],
    pub radius: f32,
    pub light: u32,
    pub instance: u32,
    pub first_photon: u32,
    pub photons: u32,
    pub first_triangle: u32,
    pub last_triangle: u32,
    pub cdf_from: f32,
    pub cdf_to: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuEmissiveTriangle {
    pub v0: [f32; 3],
    pub instance: u32,
    pub e1: [f32; 3],
    pub primitive: u32,
    pub e2: [f32; 3],
    pub cdf: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuResolve {
    pub size: [u32; 2],
    pub tone_mapper: u32,
    pub exposure: f32,
    pub gamma: f32,
    /// What a texture drawn by `fs_texture` holds.
    pub view: u32,
    pub render_size: [u32; 2],
    pub origin: [u32; 2],
}

impl From<&SceneVertex> for GpuVertex {
    fn from(vertex: &SceneVertex) -> Self {
        let snorm8 = |v: f32| (v.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8;
        let unorm8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self {
            position: vertex.position,
            normal: octahedral_encode(Vec3::from(vertex.normal)),
            uv: vertex.uv,
            tangent: u32::from_le_bytes(vertex.tangent.map(snorm8)),
            color: u32::from_le_bytes(vertex.color.map(unorm8)),
        }
    }
}

fn octahedral_encode(normal: Vec3) -> u32 {
    let n = normal / normal.abs().dot(Vec3::ONE).max(1.0e-20);
    let (x, y) = if n.z >= 0.0 {
        (n.x, n.y)
    } else {
        ((1.0 - n.y.abs()).copysign(n.x), (1.0 - n.x.abs()).copysign(n.y))
    };
    let snorm16 = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16 as u32;
    snorm16(x) | (snorm16(y) << 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn octahedral_decode(packed: u32) -> Vec3 {
        let snorm = |v: u32| (v as u16 as i16 as f32 / 32767.0).max(-1.0);
        let (x, y) = (snorm(packed), snorm(packed >> 16));
        let mut n = Vec3::new(x, y, 1.0 - x.abs() - y.abs());
        let t = (-n.z).max(0.0);
        n.x += if n.x >= 0.0 { -t } else { t };
        n.y += if n.y >= 0.0 { -t } else { t };
        n.normalize()
    }

    #[test]
    fn packed_normals_survive_in_every_octant() {
        for x in -4..=4 {
            for y in -4..=4 {
                for z in -4..=4 {
                    let Some(normal) = Vec3::new(x as f32, y as f32, z as f32).try_normalize() else { continue };
                    let decoded = octahedral_decode(octahedral_encode(normal));
                    assert!(decoded.dot(normal) > 0.99999, "{normal} became {decoded}");
                }
            }
        }
    }

    #[test]
    fn gpu_struct_sizes_match_wgsl() {
        assert_eq!(size_of::<GpuGlobals>(), 464);
        assert_eq!(size_of::<GpuBeam>(), 48);
        assert_eq!(size_of::<GpuMotion>(), 64);
        assert_eq!(size_of::<GpuInstance>(), 96);
        assert_eq!(size_of::<GpuVertex>(), 32);
        assert_eq!(size_of::<GpuLight>(), 64);
        assert_eq!(size_of::<GpuEmissiveTriangle>(), 48);
        assert_eq!(size_of::<GpuResolve>(), 40);
    }
}
