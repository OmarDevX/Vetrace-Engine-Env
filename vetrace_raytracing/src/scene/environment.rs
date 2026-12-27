use half::f16;
use vetrace_render::extension::wgpu;
use vetrace_render::{CubemapAsset, CubemapHandle, RenderAssets, RenderFrame};

/// The two sky cubemaps a scene can blend between.
pub(crate) struct EnvironmentMaps {
    slots: [EnvironmentSlot; 2],
    pub sampler: wgpu::Sampler,
}

struct EnvironmentSlot {
    key: Option<(u64, u64)>,
    view: wgpu::TextureView,
}

impl EnvironmentMaps {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let slot = || EnvironmentSlot { key: None, view: black_cubemap(device, queue) };
        Self {
            slots: [slot(), slot()],
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("vetrace_raytracing environment sampler"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    pub(crate) fn views(&self) -> [&wgpu::TextureView; 2] { [&self.slots[0].view, &self.slots[1].view] }

    /// Uploads new sky images. Returns whether a texture was replaced.
    pub(crate) fn sync(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &RenderFrame,
        assets: Option<&RenderAssets>,
    ) -> bool {
        let environment = frame.environment.as_ref();
        let handles = [environment.and_then(|e| e.primary), environment.and_then(|e| e.secondary)];
        let mut changed = false;
        for (slot, handle) in self.slots.iter_mut().zip(handles) {
            let asset = handle.and_then(|CubemapHandle(id)| Some((id, assets?.cubemaps.get(&id)?)));
            let key = asset.map(|(id, asset)| (id, asset.revision));
            if slot.key == key { continue; }
            slot.key = key;
            slot.view = asset
                .and_then(|(_, asset)| upload_cubemap(device, queue, asset))
                .unwrap_or_else(|| black_cubemap(device, queue));
            changed = true;
        }
        changed
    }
}

fn black_cubemap(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    create_cubemap(device, queue, 1, wgpu::TextureFormat::Rgba8Unorm, 4, &[0; 24])
}

fn upload_cubemap(device: &wgpu::Device, queue: &wgpu::Queue, asset: &CubemapAsset) -> Option<wgpu::TextureView> {
    let texels = asset.face_size as usize * asset.face_size as usize * 6;
    if texels == 0 { return None; }
    if asset.rgba16f.len() == texels * 4 {
        // A single infinite texel would turn every path that sees it white. Also turns
        // what is not a number into 0.
        let usable = |bits: u16| f16::from_f32(f16::from_bits(bits).to_f32().max(0.0).min(60_000.0));
        let pixels: Vec<u16> = asset
            .rgba16f
            .iter()
            .map(|bits| usable(*bits).to_bits())
            .collect();
        let bytes = bytemuck::cast_slice(&pixels);
        return Some(create_cubemap(device, queue, asset.face_size, wgpu::TextureFormat::Rgba16Float, 8, bytes));
    }
    (asset.rgba8.len() == texels * 4).then(|| {
        create_cubemap(device, queue, asset.face_size, wgpu::TextureFormat::Rgba8UnormSrgb, 4, &asset.rgba8)
    })
}

fn create_cubemap(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    face_size: u32,
    format: wgpu::TextureFormat,
    bytes_per_texel: u32,
    pixels: &[u8],
) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: face_size, height: face_size, depth_or_array_layers: 6 };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("vetrace_raytracing environment"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(face_size * bytes_per_texel),
            rows_per_image: Some(face_size),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..Default::default()
    })
}
