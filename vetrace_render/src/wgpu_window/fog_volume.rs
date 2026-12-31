use super::*;

/// Fog as light and shadows make it; see `fog.wgsl`.
pub const FOG_WGSL: &str = include_str!("fog.wgsl");
/// What shaders need that light [`FogVolume`]'s cells, after [`FOG_WGSL`].
pub const FOG_LIGHT_WGSL: &str = include_str!("fog_light.wgsl");
/// `FOG_CELLS` in the shader.
const CELLS: [u32; 3] = [160, 90, 64];

pub(super) const FOG_SHADOWS_WGSL: &str = concat!(
    include_str!("default_material_bindings.wgsl"),
    include_str!("default_material_lighting.wgsl"),
    include_str!("fog.wgsl"),
    include_str!("fog_light.wgsl"),
    include_str!("fog_shadows.wgsl"),
);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuFog {
    view_proj: [[f32; 4]; 4],
    inverse_view_proj: [[f32; 4]; 4],
    previous_view_proj: [[f32; 4]; 4],
    camera_position: [f32; 4],
    forward: [f32; 4],
    previous_position: [f32; 4],
    previous_forward: [f32; 4],
    color: [f32; 4],
    to_sun: [f32; 4],
    sun: [f32; 4],
    jitter: [f32; 4],
}

/// The grid of cells in front of the camera that holds the light in the fog there. Every
/// frame, [`Self::prepare`] it, light its cells with a shader of your own, and
/// [`Self::gather`] what the camera sees of that.
pub struct FogVolume {
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    look_layout: wgpu::BindGroupLayout,
    light_layout: wgpu::BindGroupLayout,
    glows: bool,
    /// Of a single cell without fog.
    empty: wgpu::TextureView,
    empty_group: wgpu::BindGroup,
    cells: Option<FogCells>,
    look: [[f32; 4]; 3],
    /// The view of the frame before, and how many there were.
    before: (Mat4, Vec3, Vec3),
    frames: u32,
}

struct FogCells {
    gathered: wgpu::TextureView,
    look_group: wgpu::BindGroup,
    /// For even and odd frames, which keep their light in turn.
    light_groups: [wgpu::BindGroup; 2],
    gather_groups: [wgpu::BindGroup; 2],
    gather: wgpu::ComputePipeline,
}

impl FogVolume {
    /// Share of its light that a cell keeps from frame to frame, in pictures that move.
    pub const KEPT: f32 = 0.92;

    /// Fog that `glows` is a bit bright even in the dark, in place of light from the
    /// surroundings that nothing brings to it.
    pub fn new(device: &wgpu::Device, glows: bool) -> Self {
        let sampled = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
            count: None,
        };
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let target = wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: LIGHT_FORMAT,
            view_dimension: wgpu::TextureViewDimension::D3,
        };
        let stage = wgpu::ShaderStages::COMPUTE;
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let look_layout = layout("vetrace fog", &[entry(6, stage, uniform), sampled(7, stage), entry(8, stage, sampler)]);
        let light_layout = layout("vetrace fog light", &[
            entry(6, stage, uniform),
            entry(8, stage, sampler),
            sampled(9, stage),
            entry(10, stage, target),
            sampled(11, stage),
            entry(12, stage, target),
        ]);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vetrace fog uniform"),
            size: size_of::<GpuFog>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vetrace fog sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let empty = fog_cells(device, [1; 3]);
        let empty_group = look_group(device, &look_layout, &uniform, &empty, &sampler);
        Self { uniform, sampler, look_layout, light_layout, glows, empty, empty_group, cells: None, look: Default::default(), before: Default::default(), frames: 0 }
    }

    /// What the fog's looks depend on, besides the view and what lights it.
    pub fn look(&self) -> [[f32; 4]; 3] { self.look }
    /// Of [`Self::look_group`], for [`FOG_WGSL`] in group 2 of a compute shader.
    pub fn look_layout(&self) -> &wgpu::BindGroupLayout { &self.look_layout }
    /// Of [`Self::light_group`], for a shader with [`FOG_LIGHT_WGSL`], in group 2.
    pub fn light_layout(&self) -> &wgpu::BindGroupLayout { &self.light_layout }
    pub fn look_group(&self) -> &wgpu::BindGroup { self.cells.as_ref().map_or(&self.empty_group, |cells| &cells.look_group) }
    /// What the shader that lights the cells is run with, unless there is no fog.
    pub fn light_group(&self) -> Option<&wgpu::BindGroup> { self.cells.as_ref().map(|cells| &cells.light_groups[self.frames as usize % 2]) }

    fn gathered(&self) -> &wgpu::TextureView { self.cells.as_ref().map_or(&self.empty, |cells| &cells.gathered) }
    /// The three bindings of `fog.wgsl`.
    pub(crate) fn bindings(&self) -> [wgpu::BindGroupEntry<'_>; 3] { fog_bindings(&self.uniform, self.gathered(), &self.sampler) }
    /// Tells whether bind groups made from [`Self::bindings`] are out of date.
    pub(super) fn shown(&self) -> (wgpu::Buffer, wgpu::TextureView) { (self.uniform.clone(), self.gathered().clone()) }

    /// Makes or frees the cells, and takes in the frame's fog and camera. The cells keep the
    /// share `kept` of their light. With `None`, all fog is as it is in the sun, and there are
    /// no cells to light.
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &RenderFrame, view_projection: Mat4, kept: Option<f32>) {
        let fog = frame.fog.as_ref().filter(|_| is_foggy(frame));
        if fog.is_none() || kept.is_none() {
            self.cells = None;
        } else if self.cells.is_none() {
            self.cells = Some(self.make_cells(device));
            self.frames = 0;
        }
        let camera = &frame.camera;
        let (sun_direction, sun_color, sun_intensity, ambient) = primary_light_for_frame(frame);
        // Scenes without any light get some.
        let has_sun = !frame.directional_lights.is_empty() || (frame.point_lights.is_empty() && frame.spot_lights.is_empty());
        let sun_color = if has_sun { sun_color.max(Vec3::ZERO) * sun_intensity.max(0.0) } else { Vec3::ZERO };
        let glow = if self.glows { 0.45 + 0.55 * ambient * frame.settings.ambient_fallback_scale.clamp(0.0, 1.0) } else { 0.0 };
        let view = (view_projection, camera.position, camera_forward(camera));
        let first = self.frames == 0;
        let (previous_view_projection, previous_position, previous_forward) = if first { view } else { self.before };
        self.before = view;
        self.frames = self.frames.wrapping_add(1).max(1);
        // The R3 sequence, which spreads any number of points evenly.
        let jitter = [0.8191725_f64, 0.6710436, 0.5497005].map(|step| (0.5 + f64::from(self.frames) * step).fract() as f32);
        self.look = [
            fog.map_or([0.0; 4], |fog| fog.color.max(Vec3::ZERO).extend(fog.density).to_array()),
            (-sun_direction).try_normalize().unwrap_or(Vec3::Y).extend(fog.map_or(0.0, |fog| fog.anisotropy)).to_array(),
            sun_color.extend(glow).to_array(),
        ];
        let [color, to_sun, sun] = self.look;
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&GpuFog {
            view_proj: view_projection.to_cols_array_2d(),
            inverse_view_proj: view_projection.inverse().to_cols_array_2d(),
            previous_view_proj: previous_view_projection.to_cols_array_2d(),
            camera_position: camera.position.extend(1.0).to_array(),
            forward: view.2.extend(0.0).to_array(),
            previous_position: previous_position.extend(kept.filter(|_| !first).unwrap_or(0.0)).to_array(),
            previous_forward: previous_forward.extend(0.0).to_array(),
            color,
            to_sun,
            sun,
            jitter: [jitter[0], jitter[1], jitter[2], 0.0],
        }));
    }

    /// Adds up the light in the cells along the way to the camera, once they are lit.
    pub fn gather(&self, pass: &mut wgpu::ComputePass<'_>) {
        let Some(cells) = self.cells.as_ref() else { return; };
        pass.set_pipeline(&cells.gather);
        pass.set_bind_group(2, &cells.gather_groups[self.frames as usize % 2], &[]);
        pass.dispatch_workgroups(CELLS[0].div_ceil(8), CELLS[1].div_ceil(8), 1);
    }

    /// How many workgroups of `size` it takes to light all cells.
    pub fn light_groups(size: [u32; 3]) -> [u32; 3] { std::array::from_fn(|i| CELLS[i].div_ceil(size[i])) }

    fn make_cells(&self, device: &wgpu::Device) -> FogCells {
        let light = [(); 2].map(|_| fog_cells(device, CELLS));
        // Fog that glows by itself is not looked at for soft light.
        let soft = [(); 2].map(|_| fog_cells(device, if self.glows { [1; 3] } else { CELLS }));
        let gathered = fog_cells(device, CELLS);
        // Reads the light of the frame `from`, and writes that of the other one or `target`.
        let group = |from: usize, target: Option<&wgpu::TextureView>| {
            let [uniform, _, sampler] = fog_bindings(&self.uniform, &light[from], &self.sampler);
            let view = |binding, view| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) };
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vetrace fog light"),
                layout: &self.light_layout,
                entries: &[
                    uniform,
                    sampler,
                    view(9, &light[from]),
                    view(10, target.unwrap_or(&light[1 - from])),
                    view(11, &soft[from]),
                    view(12, &soft[1 - from]),
                ],
            })
        };
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vetrace fog gathering"),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("fog.wgsl"), include_str!("fog_light.wgsl")).into()),
        });
        FogCells {
            look_group: look_group(device, &self.look_layout, &self.uniform, &gathered, &self.sampler),
            light_groups: [group(1, None), group(0, None)],
            gather_groups: [group(0, Some(&gathered)), group(1, Some(&gathered))],
            gather: fog_pipeline(device, &module, &[None, None, Some(&self.light_layout)], "gather_fog"),
            gathered,
        }
    }
}

fn is_foggy(frame: &RenderFrame) -> bool { frame.fog.as_ref().is_some_and(|fog| fog.enabled && fog.density > 0.0) }

fn fog_bindings<'a>(uniform: &'a wgpu::Buffer, cells: &'a wgpu::TextureView, sampler: &'a wgpu::Sampler) -> [wgpu::BindGroupEntry<'a>; 3] {
    [
        wgpu::BindGroupEntry { binding: 6, resource: uniform.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(cells) },
        wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::Sampler(sampler) },
    ]
}

fn look_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, uniform: &wgpu::Buffer, cells: &wgpu::TextureView, sampler: &wgpu::Sampler) -> wgpu::BindGroup {
    let entries = fog_bindings(uniform, cells, sampler);
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("vetrace fog"), layout, entries: &entries })
}

fn fog_cells(device: &wgpu::Device, [width, height, depth_or_array_layers]: [u32; 3]) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("vetrace fog cells"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: LIGHT_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

fn fog_pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule, layouts: &[Option<&wgpu::BindGroupLayout>], entry: &str) -> wgpu::ComputePipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vetrace fog pipeline layout"),
        bind_group_layouts: layouts,
        immediate_size: 0,
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("vetrace fog pipeline"),
        layout: Some(&layout),
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

pub(super) const FOG_BACKGROUND_WGSL: &str =
    concat!(include_str!("environment_bindings.wgsl"), include_str!("fog.wgsl"), include_str!("fog_background.wgsl"));

pub(super) fn fog_background_pipeline(device: &wgpu::Device, camera_layout: &wgpu::BindGroupLayout, environment_layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vetrace fog background"),
        source: wgpu::ShaderSource::Wgsl(FOG_BACKGROUND_WGSL.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vetrace fog background"),
        bind_group_layouts: &[Some(camera_layout), None, Some(environment_layout)],
        immediate_size: 0,
    });
    let over = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::SrcAlpha, operation: wgpu::BlendOperation::Add };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vetrace fog background"),
        layout: Some(&layout),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_main"), buffers: &[], compilation_options: Default::default() },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: LIGHT_FORMAT,
                blend: Some(wgpu::BlendState { color: over, alpha: over }),
                write_mask: wgpu::ColorWrites::COLOR,
            })],
            compilation_options: Default::default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Lights the fog of the normal renderer.
pub(crate) struct FogLight {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
}

impl FogLight {
    fn new(device: &wgpu::Device, camera_layout: &wgpu::BindGroupLayout, fog_layout: &wgpu::BindGroupLayout) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vetrace fog shadows"),
            entries: &[
                entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(7, wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                }),
                entry(8, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vetrace fog shadows"),
            source: wgpu::ShaderSource::Wgsl(FOG_SHADOWS_WGSL.into()),
        });
        Self {
            pipeline: fog_pipeline(device, &module, &[Some(&layout), Some(camera_layout), Some(fog_layout)], "light_fog"),
            layout,
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vetrace fog lights"),
                size: size_of::<CustomShaderUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }
}

impl WgpuRenderer {
    /// Makes this frame's fog, once its shadows are drawn. With `lit` false, an extension
    /// does.
    pub(super) fn light_fog(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &RenderFrame, shadow_info: &ShadowInfo, lit: bool) {
        let device = &self.core.device;
        let environment = &mut self.environment;
        if !is_foggy(frame) {
            environment.fog_background = None;
        } else if environment.fog_background.is_none() {
            environment.fog_background = Some(fog_background_pipeline(device, &self.scene.camera_layout, &environment.environment_layout));
        }
        let view_projection = camera_matrix_for_surface(frame, self.core.config.width, self.core.config.height);
        environment.fog.prepare(device, &self.core.queue, frame, view_projection, lit.then_some(FogVolume::KEPT));
        let Some(fog_group) = environment.fog.light_group() else { return; };
        let light = environment
            .fog_light
            .get_or_insert_with(|| FogLight::new(device, &self.scene.camera_layout, environment.fog.light_layout()));
        let mut lights = material_uniform_from_material(&Material::default(), None, frame);
        shadow_info.write_to(&mut lights, self.shadows.shadow_target.size);
        self.core.queue.write_buffer(&light.uniform, 0, bytemuck::bytes_of(&lights));
        let shadows = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vetrace fog shadows"),
            layout: &light.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: light.uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&self.shadows.shadow_target.view) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::Sampler(&self.shadows.shadow_sampler) },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("vetrace fog"), timestamp_writes: None });
        pass.set_pipeline(&light.pipeline);
        pass.set_bind_group(0, &shadows, &[]);
        pass.set_bind_group(1, &self.scene.camera_bind_group, &[]);
        pass.set_bind_group(2, fog_group, &[]);
        let [x, y, z] = FogVolume::light_groups([4; 3]);
        pass.dispatch_workgroups(x, y, z);
        environment.fog.gather(&mut pass);
    }

    /// Shows the fog of `extension`, or else the engine's own, to what is rasterized.
    pub(super) fn show_fog(&mut self, extension: Option<usize>) {
        let fog = extension.and_then(|index| self.extensions[index].fog()).unwrap_or(&self.environment.fog);
        let shown = fog.shown();
        if self.environment.shown_fog == shown { return; }
        self.environment.environment_bind_group = self.environment.bindings.group(&self.core.device, &self.environment.environment_layout, fog);
        self.environment.shown_fog = shown;
    }
}
