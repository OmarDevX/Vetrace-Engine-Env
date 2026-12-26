use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use wgpu::util::DeviceExt;

use super::*;
use crate::components::PostProcessing;

/// Rows of 256 bytes, as copies to buffers need.
const CELLS: (u32, u32) = (64, 36);
const ROW_BYTES: u32 = CELLS.0 * 4;
/// How bright a scene is that looks right as it is, such as a sunny day.
const DAYLIGHT: f32 = 0.4;
/// Eyes get used to a part of any difference, on a logarithmic scale. With all of it,
/// nights would look like days.
const ADAPTED: f32 = 0.65;
/// Base 2 logarithm of the least that a cell measures.
const DARK: f32 = -7.0;
/// More than any cell measures that shows some of the scene.
const EMPTY: f32 = 100.0;

const FREE: u8 = 0;
const RECORDED: u8 = 1;
const MAPPING: u8 = 2;
const MAPPED: u8 = 3;

struct Readback {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// The exposure of the picture that was measured.
    exposure: f32,
}

/// Finds the exposure that suits the scene, for `PostProcessing::auto_exposure`. It
/// measures the picture a few frames late, which its slow changes hide.
pub(crate) struct ExposureMeter {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    cells: wgpu::Texture,
    readbacks: [Readback; 3],
    adaptation: Adaptation,
    updated: Instant,
}

impl ExposureMeter {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vetrace exposure meter layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let format = wgpu::TextureFormat::R32Float;
        let pipeline = create_custom_post_process_pipeline(
            device,
            &layout,
            include_str!("exposure_meter.wgsl"),
            "vetrace exposure meter pipeline",
            format,
        );
        let cells = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vetrace exposure meter cells"),
            size: wgpu::Extent3d { width: CELLS.0, height: CELLS.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let readbacks = std::array::from_fn(|_| Readback {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vetrace exposure meter readback"),
                size: (ROW_BYTES * CELLS.1) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
            state: Arc::new(AtomicU8::new(FREE)),
            exposure: 1.0,
        });
        Self { layout, pipeline, cells, readbacks, adaptation: Adaptation::default(), updated: Instant::now() }
    }

    /// Takes in what has been measured, and returns the exposure for the next frame.
    pub fn update(&mut self, device: &wgpu::Device, post: &PostProcessing) -> f32 {
        for readback in &self.readbacks {
            if readback.state.load(Ordering::Acquire) != RECORDED { continue; }
            readback.state.store(MAPPING, Ordering::Release);
            let state = readback.state.clone();
            readback.buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
                state.store(if result.is_ok() { MAPPED } else { FREE }, Ordering::Release);
            });
        }
        // Only runs callbacks that are ready.
        let _ = device.poll(wgpu::PollType::Poll);
        for readback in &self.readbacks {
            if readback.state.load(Ordering::Acquire) != MAPPED { continue; }
            if let Ok(mapped) = readback.buffer.slice(..).get_mapped_range() {
                if let Some(brightness) = scene_brightness(bytemuck::cast_slice(&mapped).to_vec()) {
                    self.adaptation.look(brightness, readback.exposure);
                }
            }
            readback.buffer.unmap();
            readback.state.store(FREE, Ordering::Release);
        }
        let seconds = self.updated.elapsed().as_secs_f32();
        self.updated = Instant::now();
        self.adaptation.advance(seconds, post)
    }

    /// Records the measurement of a finished picture, if a buffer is free. `area` is
    /// `RenderSettings::visible_area`, and `background` the colour of what has none of
    /// the scene in it.
    pub fn measure(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        picture: &wgpu::TextureView,
        area: [f32; 4],
        background: Option<[f32; 4]>,
        post: &PostProcessing,
    ) {
        let Some(readback) = self.readbacks.iter_mut().find(|r| r.state.load(Ordering::Acquire) == FREE) else { return; };
        let uniform = [
            [CELLS.0 as f32, CELLS.1 as f32, f32::from_bits(post.tone_mapper.shader_value() as u32), post.gamma],
            background.unwrap_or([-1.0; 4]),
            area,
        ];
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vetrace exposure meter uniform"),
            contents: bytemuck::cast_slice(&uniform),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vetrace exposure meter bind group"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(picture) },
                wgpu::BindGroupEntry { binding: 1, resource: uniform.as_entire_binding() },
            ],
        });
        let cells = self.cells.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vetrace exposure meter pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &cells,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        encoder.copy_texture_to_buffer(
            self.cells.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback.buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ROW_BYTES), rows_per_image: None },
            },
            self.cells.size(),
        );
        readback.exposure = post.exposure.max(0.0001);
        readback.state.store(RECORDED, Ordering::Release);
    }
}

/// How bright a picture is overall, from the logarithms of its parts. What is in deep
/// shade doesn't count, nor do lamps and the sun. None if it hardly shows any scene.
fn scene_brightness(mut cells: Vec<f32>) -> Option<f32> {
    cells.retain(|cell| *cell < EMPTY);
    if cells.len() < 20 { return None; }
    cells.sort_by(f32::total_cmp);
    let counted = &cells[cells.len() / 2..cells.len() * 95 / 100];
    Some((counted.iter().sum::<f32>() / counted.len() as f32).exp2())
}

#[derive(Default)]
struct Adaptation {
    /// Of the scene, as last measured.
    brightness: Option<f32>,
    exposure: Option<f32>,
    adapting: bool,
    /// Whether there has been more than black.
    seen: bool,
}

impl Adaptation {
    /// Takes in how bright a picture was that had this exposure.
    fn look(&mut self, brightness: f32, exposure: f32) {
        let black = brightness <= (DARK + 0.01).exp2();
        if !black && !self.seen {
            // The first look at a scene needs no getting used to.
            self.seen = true;
            self.exposure = None;
        }
        self.brightness = Some(brightness / exposure);
    }

    fn advance(&mut self, seconds: f32, post: &PostProcessing) -> f32 {
        let min = post.min_exposure.max(0.0001);
        let max = post.max_exposure.max(min);
        let Some(brightness) = self.brightness else { return 1.0_f32.clamp(min, max); };
        let target = (DAYLIGHT / brightness).powf(ADAPTED).clamp(min, max);
        let exposure = self.exposure.unwrap_or(if self.seen { target } else { 1.0 }).clamp(min, max);
        let difference = (target / exposure).log2();
        // Small changes, such as from something that walks by, don't matter.
        self.adapting = difference.abs() > if self.adapting { 0.01 } else { 0.1 };
        let step = if self.adapting { 1.0 - (-seconds * post.adaptation_speed.max(0.0)).exp() } else { 0.0 };
        let exposure = exposure * (difference * step).exp2();
        self.exposure = Some(exposure);
        exposure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> PostProcessing { PostProcessing { auto_exposure: true, ..PostProcessing::default() } }

    #[test]
    fn brightness_ignores_deep_shade_and_lamps() {
        let mut cells = vec![-7.0; 100];
        cells[45..96].fill(-3.0);
        cells[96..].fill(3.0);
        assert_eq!(scene_brightness(cells), Some(0.125));
        assert_eq!(scene_brightness(vec![1000.0; 100]), None);
    }

    #[test]
    fn the_first_look_is_right_at_once_and_later_ones_take_time() {
        let mut eye = Adaptation::default();
        // A game that loads, or the darkest corner of a cellar.
        eye.look(DARK.exp2(), 1.0);
        let searching = eye.advance(0.1, &settings());
        assert!(searching > 1.0 && searching < 2.0, "{searching}");
        eye.look(0.02, 2.0);
        let dark = eye.advance(0.1, &settings());
        assert!((dark - 11.0).abs() < 0.1, "{dark}");

        eye.look(DAYLIGHT, 1.0);
        let soon = eye.advance(0.1, &settings());
        assert!(soon > 5.0 && soon < 9.9, "{soon}");
        for _ in 0..60 { eye.advance(0.1, &settings()); }
        let later = eye.advance(0.1, &settings());
        assert!((later - 1.0).abs() < 0.02, "{later}");

        eye.look(DAYLIGHT * 1.05, 1.0);
        assert_eq!(eye.advance(0.1, &settings()), later);
    }

    #[test]
    fn limits_keep_nights_dark() {
        let mut eye = Adaptation::default();
        eye.look(0.1, 1000.0);
        assert_eq!(eye.advance(0.1, &settings()), settings().max_exposure);
        assert_eq!(eye.advance(0.1, &PostProcessing { max_exposure: 2.0, ..settings() }), 2.0);

        // Black hides how dark it is, so it has to brighten more to find out.
        let mut eye = Adaptation { brightness: Some(10.0), exposure: Some(0.12), adapting: false, seen: true };
        for _ in 0..100 {
            let exposure = eye.advance(0.1, &settings());
            eye.look((0.01 * exposure).max(DARK.exp2()), exposure);
        }
        assert!((eye.advance(0.1, &settings()) - 11.0).abs() < 0.2);
    }
}
