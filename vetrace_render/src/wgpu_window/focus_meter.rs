use wgpu::util::DeviceExt;

use super::readback::Readbacks;
use super::*;

pub(super) const FOCUS_METER_WGSL: &str = include_str!("focus_meter.wgsl");

/// Places that are measured.
const PLACES: u32 = 64;
/// Radius of the disc in the middle that they are in, as a part of the picture's height.
const RADIUS: f32 = 0.025;
/// How quickly the lens turns.
const SPEED: f32 = 8.0;

/// Finds the distance of what is in the middle of the picture, for
/// `DepthOfField::auto_focus`. It sees everything that is drawn, a few frames late.
pub(crate) struct FocusMeter {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    places: wgpu::Texture,
    readbacks: Readbacks<()>,
    focus: Focus,
    updated: Instant,
}

impl FocusMeter {
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vetrace focus meter layout"),
            entries: &[
                entry(0, wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                }),
                entry(1, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
            ],
        });
        let format = wgpu::TextureFormat::R32Float;
        let pipeline = create_custom_post_process_pipeline(device, &layout, FOCUS_METER_WGSL, "fs_main", "vetrace focus meter pipeline", format);
        let places = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vetrace focus meter places"),
            size: wgpu::Extent3d { width: PLACES, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let readbacks = Readbacks::new(device, &places);
        Self { layout, pipeline, places, readbacks, focus: Focus::default(), updated: Instant::now() }
    }

    /// Takes in what has been measured, and returns the distance for the next frame, if
    /// anything has been seen yet.
    pub fn update(&mut self, device: &wgpu::Device) -> Option<f32> {
        for (distances, ()) in self.readbacks.take(device) { self.focus.look(distances); }
        let seconds = self.updated.elapsed().as_secs_f32();
        self.updated = Instant::now();
        self.focus.advance(seconds)
    }

    /// Records the measurement of the scene's depth, if a buffer is free. `area` is
    /// `RenderSettings::visible_area`.
    pub fn measure(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, depth: &wgpu::TextureView, camera: &Camera, area: [f32; 4]) {
        if !self.readbacks.has_room() { return; }
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vetrace focus meter uniform"),
            contents: bytemuck::cast_slice(&[[camera.near, camera.far, PLACES as f32, RADIUS], area]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vetrace focus meter bind group"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth) },
                wgpu::BindGroupEntry { binding: 1, resource: uniform.as_entire_binding() },
            ],
        });
        let places = self.places.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vetrace focus meter pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &places,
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
        self.readbacks.record(encoder, &self.places, ());
    }
}

/// What the lens is focused on.
#[derive(Default)]
struct Focus {
    wanted: Option<f32>,
    now: Option<f32>,
    turning: bool,
}

impl Focus {
    /// Takes in how far away everything in the middle is.
    fn look(&mut self, mut distances: Vec<f32>) {
        if distances.is_empty() { return; }
        distances.sort_by(f32::total_cmp);
        // Things in front count more than what shows between them, such as twigs.
        let nearest = distances[distances.len() / 4];
        self.wanted = Some(nearest);
        let Some(before) = self.now else { return; };
        if nearest < before * 1.1 { return; }
        // It stays with what it is focused on while some of that is left, or it would jump
        // between a thin thing and what is behind it.
        let same: Vec<f32> = distances.iter().copied().filter(|distance| (distance / before).ln().abs() < 0.1).collect();
        if same.len() >= distances.len() / 8 { self.wanted = Some(same[same.len() / 2]); }
    }

    fn advance(&mut self, seconds: f32) -> Option<f32> {
        let wanted = self.wanted?.max(0.01);
        let now = self.now.unwrap_or(wanted);
        // It rests in between, so that `Reference` can refine a picture.
        let difference = (wanted / now).ln().abs();
        self.turning = difference > if self.turning { 0.001 } else { 0.005 };
        // Lenses turn by as much from 1 meter to 2 as from there to infinity.
        let step = 1.0 - (-seconds * SPEED).exp();
        self.now = Some(if self.turning { 1.0 / (1.0 / now + (1.0 / wanted - 1.0 / now) * step) } else { now });
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `share` of the middle is something at `near`, and the rest is at `far`.
    fn view(share: f32, near: f32, far: f32) -> Vec<f32> {
        (0..PLACES).map(|i| if (i as f32) < share * PLACES as f32 { near } else { far }).collect()
    }

    fn settled(focus: &mut Focus) -> f32 {
        for _ in 0..200 { focus.advance(0.02); }
        focus.advance(0.02).unwrap()
    }

    #[test]
    fn it_focuses_on_what_is_in_front_and_takes_a_moment() {
        let mut focus = Focus::default();
        assert_eq!(focus.advance(0.1), None);
        focus.look(view(0.4, 2.0, 50.0));
        assert_eq!(focus.advance(0.0), Some(2.0), "the first look is right at once");
        focus.look(view(0.0, 2.0, 8.0));
        let soon = focus.advance(0.05).unwrap();
        assert!(soon > 2.2 && soon < 4.0, "{soon}");
        let later = settled(&mut focus);
        assert!((later - 8.0).abs() < 0.05, "{later}");
        assert_eq!(focus.advance(0.02), Some(later), "it rests");
    }

    #[test]
    fn it_stays_with_a_twig_until_that_is_gone() {
        let mut focus = Focus::default();
        focus.look(view(0.1, 1.5, 30.0));
        assert_eq!(focus.advance(0.0), Some(30.0), "too thin to find");
        focus.look(view(0.3, 1.5, 30.0));
        assert!((settled(&mut focus) - 1.5).abs() < 0.01);
        focus.look(view(0.15, 1.52, 30.0));
        assert!((settled(&mut focus) - 1.52).abs() < 0.01);
        focus.look(view(0.05, 1.52, 30.0));
        assert!((settled(&mut focus) - 30.0).abs() < 0.2);
    }
}
