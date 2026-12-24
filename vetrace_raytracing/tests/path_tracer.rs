//! Checks the path tracer against results that can be worked out without it.
//!
//! These need a GPU (or software driver) with ray queries, and skip themselves
//! when there is none. Mesa's lavapipe works: point `VK_ICD_FILENAMES` at its
//! `lvp_icd.json`. Set `VETRACE_REQUIRE_RAY_QUERY=1` to fail instead of skip.

use std::f32::consts::PI;

use glam::{Mat4, Quat, Vec3};
use vetrace_core::{Engine, Plugin, Transform};
use vetrace_raytracing::*;
use vetrace_render::extension::{scene_geometry, wgpu, SceneGeometry};
use vetrace_render::*;

struct Harness {
    device: wgpu::Device,
    queue: wgpu::Queue,
    tracer: PathTracer,
}

struct TestResources<'a> {
    encoder: &'a mut wgpu::CommandEncoder,
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    assets: Option<&'a RenderAssets>,
}

impl SceneResources for TestResources<'_> {
    fn encoder(&mut self) -> &mut wgpu::CommandEncoder { self.encoder }
    fn geometry(&mut self, object: &RenderObject) -> Option<SceneGeometry> { scene_geometry(object, self.assets) }
    fn texture(&mut self, handle: TextureHandle, srgb: bool) -> Option<wgpu::TextureView> {
        let asset = self.assets?.textures.get(&handle.0)?;
        let size = wgpu::Extent3d { width: asset.width, height: asset.height, depth_or_array_layers: 1 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(asset.width * 4),
            rows_per_image: None,
        };
        self.queue.write_texture(texture.as_image_copy(), &asset.rgba8, layout, size);
        Some(texture.create_view(&Default::default()))
    }
}

impl Harness {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
        let adapter = adapters.into_iter().find(|adapter| adapter.features().contains(required_features()));
        let Some(adapter) = adapter else {
            assert!(
                std::env::var_os("VETRACE_REQUIRE_RAY_QUERY").is_none(),
                "no adapter supports hardware ray queries"
            );
            eprintln!("skipped: no adapter supports hardware ray queries");
            return None;
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_features: required_features(),
            required_limits: required_limits(&adapter, wgpu::Limits::default(), 16),
            experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
            memory_hints: Default::default(),
            trace: Default::default(),
        }))
        .expect("device with ray queries");
        let tracer = PathTracer::new(&device, &queue, 16);
        Some(Self { device, queue, tracer })
    }

    /// Average linear radiance per pixel after `samples` samples.
    fn render(&mut self, scene: &Scene, settings: &RaytracingSettings, size: u32, samples: u32) -> Vec<Vec3> {
        let frame = build_render_frame(&scene.engine);
        let assets = scene.engine.get_resource::<RenderAssets>();
        let camera = &frame.camera;
        let view_projection = Mat4::perspective_rh(camera.fov_y_radians, 1.0, camera.near, camera.far)
            * Mat4::look_at_rh(camera.position, camera.target, camera.up);
        let settings = RaytracingSettings { samples_per_frame: samples.min(64), max_samples: samples, ..settings.clone() };
        loop {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let mut resources =
                TestResources { encoder: &mut encoder, device: &self.device, queue: &self.queue, assets };
            self.tracer.prepare(&mut resources, &frame, assets, &settings, (size, size), view_projection, scene.background);
            self.tracer.trace(&mut encoder);
            self.queue.submit([encoder.finish()]);
            if self.tracer.stats().accumulated_samples >= samples { break; }
        }
        self.read_image(size)
    }

    fn read_image(&self, size: u32) -> Vec<Vec3> {
        let bytes = size as u64 * size as u64 * 16;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(self.tracer.accumulation_buffer(), 0, &staging, 0, bytes);
        self.queue.submit([encoder.finish()]);
        staging.slice(..).map_async(wgpu::MapMode::Read, |result| result.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = staging.slice(..).get_mapped_range().expect("mapped");
        bytemuck::cast_slice::<u8, [f32; 4]>(&mapped)
            .iter()
            .map(|sum| Vec3::new(sum[0], sum[1], sum[2]) / sum[3])
            .collect()
    }
}

struct Scene {
    engine: Engine,
    background: [f32; 4],
}

impl Scene {
    fn new(background: f32, camera: Vec3, target: Vec3, fov_degrees: f32) -> Self {
        let mut engine = Engine::new();
        RenderPlugin::headless().initialize(&mut engine).unwrap();
        engine.insert_resource(Camera {
            position: camera,
            target,
            up: if (target - camera).normalize().y.abs() > 0.9 { Vec3::Z } else { Vec3::Y },
            fov_y_radians: fov_degrees.to_radians(),
            near: 0.01,
            far: 1000.0,
        });
        let mut scene = Self { engine, background: [background, background, background, 1.0] };
        // Scenes without any light get the engine's fallback sun. A light that
        // is switched off keeps it out of the comparisons.
        scene.sun(Vec3::NEG_Y, 0.0);
        scene
    }

    fn add(&mut self, primitive: PrimitiveShape, size: Vec3, position: Vec3, rotation: Quat, material: Material) {
        self.engine
            .spawn_actor("object")
            .with(Transform { translation: position, rotation, scale: Vec3::ONE })
            .bundle(RenderBundle {
                shape: Shape { primitive, size },
                material,
                renderable: Renderable { visible: true, ..Renderable::default() },
            })
            .build();
    }

    fn sun(&mut self, direction: Vec3, intensity: f32) {
        self.engine
            .spawn_actor("sun")
            .with(Transform::default())
            .with(DirectionalLight { direction, color: Vec3::ONE, intensity, shadow_mode: ShadowMode::Soft, ..DirectionalLight::default() })
            .build();
    }
}

fn matte(albedo: f32) -> Material {
    Material { base_color: Vec3::splat(albedo), roughness: 1.0, metallic: 0.0, ..Material::default() }
}

/// No clamping and point-like lights, so results can be compared exactly.
fn exact(max_bounces: u32) -> RaytracingSettings {
    RaytracingSettings { max_bounces, firefly_clamp: 0.0, sun_angular_radius: 0.0, light_radius: 0.0, ..Default::default() }
}

fn mean(pixels: &[Vec3]) -> f32 { pixels.iter().map(|p| p.element_mean()).sum::<f32>() / pixels.len() as f32 }

trait ElementMean {
    fn element_mean(&self) -> f32;
}

impl ElementMean for Vec3 {
    fn element_mean(&self) -> f32 { (self.x + self.y + self.z) / 3.0 }
}

fn center(pixels: &[Vec3], size: u32) -> f32 { pixels[(size / 2 * size + size / 2) as usize].element_mean() }

fn assert_close(actual: f32, expected: f32, tolerance: f32, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance * expected.abs().max(1.0e-3),
        "{what}: got {actual}, expected {expected} within {}%",
        tolerance * 100.0
    );
}

/// The shader's BSDF times cosine, written out separately for the comparisons.
fn bsdf_cos(albedo: f32, roughness: f32, n: Vec3, v: Vec3, l: Vec3) -> f32 {
    let (nol, nov) = (n.dot(l), n.dot(v));
    if nol <= 0.0 || nov <= 0.0 { return 0.0; }
    let h = (v + l).normalize();
    let a2 = roughness.powi(4);
    let f = 0.04 + 0.96 * (1.0 - v.dot(h)).powi(5);
    let d = a2 / (PI * (n.dot(h).powi(2) * (a2 - 1.0) + 1.0).powi(2));
    let lambda = |c: f32| (-1.0 + (1.0 + a2 * (1.0 - c * c) / (c * c)).sqrt()) / 2.0;
    let g = 1.0 / (1.0 + lambda(nov) + lambda(nol));
    ((1.0 - f) * albedo / PI + d * g * f / (4.0 * nov * nol)) * nol
}

#[test]
fn surfaces_never_reflect_more_light_than_they_receive() {
    let Some(mut harness) = Harness::new() else { return };
    // A white object in a uniform white world should be nearly invisible.
    for (roughness, metallic, lowest) in [(1.0, 0.0, 0.93), (0.5, 0.0, 0.96), (0.1, 0.0, 0.97), (0.1, 1.0, 0.97), (0.5, 1.0, 0.85)] {
        let mut scene = Scene::new(1.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 12.0);
        let material = Material { base_color: Vec3::ONE, roughness, metallic, ..Material::default() };
        scene.add(PrimitiveShape::Sphere, Vec3::splat(2.0), Vec3::ZERO, Quat::IDENTITY, material);
        let brightness = mean(&harness.render(&scene, &exact(8), 16, 256));
        assert!(
            (lowest..=1.005).contains(&brightness),
            "roughness {roughness} metallic {metallic} reflected {brightness}"
        );
    }
}

#[test]
fn sunlight_matches_the_reflectance_formula() {
    let Some(mut harness) = Harness::new() else { return };
    let camera = Vec3::new(0.0, 3.0, 4.0);
    let sun = Vec3::new(0.4, -1.0, 0.1);
    for (albedo, roughness) in [(0.5, 1.0), (0.8, 0.4)] {
        let mut scene = Scene::new(0.0, camera, Vec3::ZERO, 0.1);
        let material = Material { base_color: Vec3::splat(albedo), roughness, ..Material::default() };
        scene.add(PrimitiveShape::Plane, Vec3::new(10.0, 0.0, 10.0), Vec3::ZERO, Quat::IDENTITY, material);
        scene.sun(sun, 3.0);
        let traced = mean(&harness.render(&scene, &exact(1), 8, 64));
        let expected = 3.0 * bsdf_cos(albedo, roughness, Vec3::Y, camera.normalize(), -sun.normalize());
        assert_close(traced, expected, 0.01, "sunlit plane");
    }
}

#[test]
fn objects_cast_shadows() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 1.0, 4.0), Vec3::ZERO, 0.1);
    scene.add(PrimitiveShape::Plane, Vec3::new(10.0, 0.0, 10.0), Vec3::ZERO, Quat::IDENTITY, matte(0.8));
    scene.sun(Vec3::NEG_Y, 3.0);
    let lit = mean(&harness.render(&scene, &exact(0), 8, 8));
    scene.add(PrimitiveShape::Cube, Vec3::splat(1.0), Vec3::new(0.0, 5.0, 0.0), Quat::IDENTITY, matte(0.8));
    let direct_only = RaytracingSettings { max_bounces: 1, ..exact(1) };
    let shadowed = mean(&harness.render(&scene, &direct_only, 8, 8));
    assert_eq!(lit, 0.0, "zero bounces only shows emitters and sky");
    assert!(shadowed < 0.02, "shadowed floor has {shadowed}");
}

#[test]
fn area_light_matches_numeric_integration() {
    let Some(mut harness) = Harness::new() else { return };
    let camera = Vec3::new(2.0, 1.5, 0.0);
    let (light_size, height, emitted) = (1.5_f32, 1.2_f32, 5.0_f32);
    for (albedo, roughness) in [(0.7, 1.0), (0.3, 0.25)] {
        let mut scene = Scene::new(0.0, camera, Vec3::ZERO, 0.1);
        let floor = Material { base_color: Vec3::splat(albedo), roughness, ..Material::default() };
        scene.add(PrimitiveShape::Plane, Vec3::new(10.0, 0.0, 10.0), Vec3::ZERO, Quat::IDENTITY, floor);
        let light = Material { base_color: Vec3::ZERO, emissive: Vec3::splat(emitted), double_sided: false, ..Material::default() };
        scene.add(
            PrimitiveShape::Plane,
            Vec3::new(light_size, 0.0, light_size),
            Vec3::new(0.0, height, 0.0),
            Quat::from_rotation_x(PI),
            light,
        );
        let traced = mean(&harness.render(&scene, &exact(1), 8, 1024));

        let steps = 400;
        let mut expected = 0.0;
        for i in 0..steps {
            for j in 0..steps {
                let offset = |k: i32| ((k as f32 + 0.5) / steps as f32 - 0.5) * light_size;
                let to_light = Vec3::new(offset(i), height, offset(j));
                let l = to_light.normalize();
                expected += emitted * bsdf_cos(albedo, roughness, Vec3::Y, camera.normalize(), l) * l.y
                    / to_light.length_squared();
            }
        }
        expected *= (light_size / steps as f32).powi(2);
        assert_close(traced, expected, 0.02, "area-lit floor");
    }
}

#[test]
fn light_bouncing_in_a_closed_room_reaches_the_geometric_series_limit() {
    let Some(mut harness) = Harness::new() else { return };
    // Every wall emits E and reflects a share R of what reaches it, so the
    // radiance everywhere is E * (1 + R + R^2 + ...) = E / (1 - R).
    let albedo = 0.5;
    let mut furnace = Scene::new(1.0, Vec3::ZERO, Vec3::NEG_Y, 60.0);
    furnace.add(PrimitiveShape::Plane, Vec3::splat(50.0), Vec3::new(0.0, -1.0, 0.0), Quat::IDENTITY, matte(albedo));
    let reflectance = mean(&harness.render(&furnace, &exact(1), 16, 512));

    let mut room = Scene::new(0.0, Vec3::ZERO, Vec3::NEG_Z, 60.0);
    let wall = Material { emissive: Vec3::ONE, ..matte(albedo) };
    room.add(PrimitiveShape::Cube, Vec3::splat(4.0), Vec3::ZERO, Quat::IDENTITY, wall);
    let traced = mean(&harness.render(&room, &exact(32), 16, 512));
    assert_close(traced, 1.0 / (1.0 - reflectance), 0.02, "closed room");
}

#[test]
fn clear_glass_neither_adds_nor_loses_light() {
    let Some(mut harness) = Harness::new() else { return };
    for (primitive, rotation) in [
        (PrimitiveShape::Sphere, Quat::IDENTITY),
        (PrimitiveShape::Plane, Quat::from_rotation_x(PI / 2.0)),
    ] {
        let mut scene = Scene::new(1.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 20.0);
        let glass = Material { base_color: Vec3::ONE, is_glass: true, roughness: 0.0, ior: 1.5, ..Material::default() };
        scene.add(primitive, Vec3::splat(2.0), Vec3::ZERO, rotation, glass);
        assert_close(mean(&harness.render(&scene, &exact(32), 16, 256)), 1.0, 0.01, "clear glass");
    }
}

#[test]
fn transparent_and_cutout_materials_let_light_through() {
    let Some(mut harness) = Harness::new() else { return };
    let half = Material { alpha: 0.25, alpha_mode: AlphaMode::Blend, base_color: Vec3::ZERO, metallic: 1.0, ..Material::default() };
    let cutout = Material { alpha: 0.4, alpha_mode: AlphaMode::Mask, alpha_cutoff: 0.5, ..Material::default() };
    let kept = Material { alpha: 0.6, base_color: Vec3::ZERO, metallic: 1.0, ..cutout.clone() };
    for (material, expected) in [(half, 0.75), (cutout, 1.0), (kept, 0.0)] {
        let mut scene = Scene::new(1.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 10.0);
        scene.add(PrimitiveShape::Plane, Vec3::splat(4.0), Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), material);
        let seen = mean(&harness.render(&scene, &exact(4), 16, 256));
        assert!((seen - expected).abs() < 0.03, "expected {expected} to show through, got {seen}");
    }
}

#[test]
fn textures_are_sampled_in_the_right_colour_space() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 10.0);
    let texture = scene.engine.get_resource_mut::<RenderAssets>().unwrap().insert_texture(TextureAsset {
        name: "grey".into(),
        width: 1,
        height: 1,
        rgba8: vec![188, 188, 188, 255],
        revision: 0,
    });
    let material = Material { emissive: Vec3::ONE, emissive_texture: Some(texture), base_color: Vec3::ZERO, ..Material::default() };
    scene.add(PrimitiveShape::Plane, Vec3::splat(4.0), Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), material);
    // sRGB 188 is about half linear brightness.
    assert_close(mean(&harness.render(&scene, &exact(0), 8, 4)), 0.503, 0.01, "emissive texture");
}

#[test]
fn growing_scenes_keep_earlier_meshes_intact() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO, 5.0);
    let glow = Material { base_color: Vec3::ZERO, emissive: Vec3::splat(2.0), ..Material::default() };
    scene.add(PrimitiveShape::Cube, Vec3::ONE, Vec3::ZERO, Quat::IDENTITY, glow);
    assert_close(center(&harness.render(&scene, &exact(0), 8, 1), 8), 2.0, 0.001, "first cube");
    // Each sphere has its own radius, so each needs its own mesh. Together they
    // overflow the initial buffers several times.
    for step in 0..4 {
        for i in 0..20 {
            let radius = 0.5 + (step * 20 + i) as f32 * 0.013;
            let position = Vec3::new(50.0 + i as f32 * 3.0, step as f32 * 3.0, 0.0);
            scene.add(PrimitiveShape::Sphere, Vec3::splat(radius), position, Quat::IDENTITY, matte(0.5));
        }
        assert_close(center(&harness.render(&scene, &exact(0), 8, 1), 8), 2.0, 0.001, "first cube after growth");
    }
    assert_eq!(harness.tracer.stats().instances, 81);
}

#[test]
fn the_image_restarts_only_when_something_changes() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.5, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 40.0);
    scene.add(PrimitiveShape::Cube, Vec3::ONE, Vec3::ZERO, Quat::IDENTITY, matte(0.5));
    let cube = scene.engine.find_actor_by_name("object").unwrap();
    harness.render(&scene, &exact(2), 8, 8);
    // Asking for one more sample continues the same image.
    let still = harness.render(&scene, &exact(2), 8, 9);
    assert_eq!(harness.tracer.stats().accumulated_samples, 9);

    // A leftover of the old image would keep the cube's old position visible,
    // so each change must match a tracer that never saw the previous state.
    let changes: [fn(&mut Scene, vetrace_core::Actor); 3] = [
        |scene, _| scene.engine.get_resource_mut::<Camera>().unwrap().position.x = 1.0,
        |scene, cube| cube.set_position(&mut scene.engine, Vec3::new(0.6, 0.2, 0.0)).unwrap(),
        |scene, cube| cube.get_component_mut::<Material>(&mut scene.engine).unwrap().base_color = Vec3::X,
    ];
    let mut previous = still;
    for change in changes {
        change(&mut scene, cube);
        vetrace_core::systems::hierarchy::propagate_global_transforms(&mut scene.engine);
        let image = harness.render(&scene, &exact(2), 8, 9);
        assert_eq!(harness.tracer.stats().accumulated_samples, 9);
        assert_ne!(image, previous, "the change is visible");
        let fresh = Harness::new().unwrap().render(&scene, &exact(2), 8, 9);
        assert_eq!(image, fresh, "nothing from before the change is left");
        previous = image;
    }
}

#[test]
fn lights_without_shadows_shine_through_their_lamp() {
    let Some(mut harness) = Harness::new() else { return };
    let mut brightness = |shadow_mode, force_light_shadows| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 1.0, 4.0), Vec3::ZERO, 0.1);
        scene.add(PrimitiveShape::Plane, Vec3::new(10.0, 0.0, 10.0), Vec3::ZERO, Quat::IDENTITY, matte(0.8));
        scene.add(PrimitiveShape::Sphere, Vec3::splat(0.5), Vec3::Y * 2.0, Quat::IDENTITY, matte(0.0));
        scene
            .engine
            .spawn_actor("lamp light")
            .with(Transform { translation: Vec3::Y * 2.0, ..Transform::default() })
            .with(PointLight { intensity: 10.0, shadow_mode, ..PointLight::default() })
            .build();
        mean(&harness.render(&scene, &RaytracingSettings { force_light_shadows, ..exact(1) }, 8, 64))
    };
    assert!(brightness(ShadowMode::None, false) > 0.3);
    assert_eq!(brightness(ShadowMode::Hard, false), 0.0);
    assert_eq!(brightness(ShadowMode::None, true), 0.0);
}

#[test]
fn raw_mode_keeps_no_history() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.5, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 40.0);
    scene.add(PrimitiveShape::Cube, Vec3::ONE, Vec3::ZERO, Quat::IDENTITY, matte(0.5));
    let reference = exact(2);
    let raw = RaytracingSettings { mode: RaytracingMode::Raw, ..exact(2) };
    harness.render(&scene, &reference, 16, 32);
    let first = harness.render(&scene, &raw, 16, 1);
    let second = harness.render(&scene, &raw, 16, 1);
    assert_eq!(harness.tracer.stats().accumulated_samples, 1);
    assert_ne!(first, second, "each frame needs its own noise");
    // Going back starts over instead of averaging onto the last raw frame.
    let restarted = harness.render(&scene, &reference, 16, 32);
    let fresh = Harness::new().unwrap().render(&scene, &reference, 16, 32);
    assert_eq!(restarted, fresh);
}
