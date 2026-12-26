use std::collections::HashSet;

use rayon::prelude::*;

use super::*;

/// Reads the pictures of a file. Unpacked, those of a large scene don't fit into memory,
/// so each core has only one at a time.
pub(crate) fn import_textures(
    engine: &mut Engine,
    document: &gltf::Document,
    folder: Option<&Path>,
    buffers: &[gltf::buffer::Data],
) -> Vec<Option<TextureHandle>> {
    let colours: HashSet<usize> = document
        .materials()
        .flat_map(|material| [material.pbr_metallic_roughness().base_color_texture(), material.emissive_texture()])
        .flatten()
        .map(|info| info.texture().source().index())
        .collect();
    let images: Vec<gltf::Image<'_>> = document.images().collect();
    let read = |image: &gltf::Image<'_>| {
        let name = image.name().map_or_else(|| format!("gltf_image_{}", image.index()), ToOwned::to_owned);
        match gltf::image::Data::from_source(image.source(), folder, buffers) {
            Ok(data) => Some(texture_asset_from_gltf_image(name, data)?.compressed(colours.contains(&image.index()))),
            Err(error) => {
                eprintln!("vetrace_render: could not load the texture `{name}`: {error}");
                None
            }
        }
    };
    let textures: Vec<Option<TextureAsset>> = images.par_iter().with_max_len(1).map(read).collect();
    let assets = render_assets_mut(engine);
    textures.into_iter().map(|texture| texture.map(|texture| assets.insert_texture(texture))).collect()
}

fn texture_asset_from_gltf_image(name: String, data: gltf::image::Data) -> Option<TextureAsset> {
    if data.width == 0 || data.height == 0 { return None; }
    let (width, height) = (data.width, data.height);
    Some(TextureAsset { name, width, height, rgba8: rgba8_from_gltf_image(data)?, ..TextureAsset::default() })
}

fn rgba8_from_gltf_image(data: gltf::image::Data) -> Option<Vec<u8>> {
    use gltf::image::Format;

    let count = data.width as usize * data.height as usize;
    let (channels, wide) = match data.format {
        Format::R8 => (1, false),
        Format::R8G8 => (2, false),
        Format::R8G8B8 => (3, false),
        Format::R8G8B8A8 => (4, false),
        Format::R16 => (1, true),
        Format::R16G16 => (2, true),
        Format::R16G16B16 => (3, true),
        Format::R16G16B16A16 => (4, true),
        // HDR pictures. The material still has its plain colour.
        _ => return None,
    };
    let bytes = if wide {
        let values = data.pixels.chunks_exact(2).map(|value| u16::from_ne_bytes([value[0], value[1]]));
        values.map(|value| ((value as u32 * 255 + 32767) / 65535) as u8).collect()
    } else {
        data.pixels
    };
    if bytes.len() < count * channels { return None; }
    if channels == 4 { return Some(bytes); }
    let pixels = bytes.chunks_exact(channels).take(count);
    Some(pixels.flat_map(|pixel| match *pixel {
        [grey] => [grey, grey, grey, 255],
        [grey, alpha] => [grey, grey, grey, alpha],
        [r, g, b, ..] => [r, g, b, 255],
        [] => [255; 4],
    }).collect())
}
