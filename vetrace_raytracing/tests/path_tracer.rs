//! Checks the path tracer against results that can be worked out without it.
//!
//! These need a GPU (or software driver) with ray queries, and skip themselves
//! when there is none. Mesa's lavapipe works: point `VK_ICD_FILENAMES` at its
//! `lvp_icd.json`. Set `VETRACE_REQUIRE_RAY_QUERY=1` to fail instead of skip.

use std::f32::consts::PI;

use glam::{Mat4, Quat, Vec3};
use vetrace_core::{Engine, Plugin, Transform};
use vetrace_raytracing::*;
use vetrace_render::extension::{SCENE_DEPTH_FORMAT, scene_geometry, wgpu, SceneGeometry};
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
        self.render_frame(scene, &frame, settings, size, samples)
    }

    /// [`Self::render`] for a frame the test has altered.
    fn render_frame(
        &mut self,
        scene: &Scene,
        frame: &RenderFrame,
        settings: &RaytracingSettings,
        size: u32,
        samples: u32,
    ) -> Vec<Vec3> {
        let assets = scene.engine.get_resource::<RenderAssets>();
        let camera = &frame.camera;
        let view_projection = Mat4::perspective_rh(camera.fov_y_radians, 1.0, camera.near, camera.far)
            * Mat4::look_at_rh(camera.position, camera.target, camera.up);
        let settings = RaytracingSettings { samples_per_frame: samples.min(64), max_samples: samples, ..settings.clone() };
        loop {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let mut resources =
                TestResources { encoder: &mut encoder, device: &self.device, queue: &self.queue, assets };
            self.tracer.prepare(&mut resources, frame, assets, &settings, (size, size), view_projection, scene.background);
            self.tracer.trace(&mut encoder);
            self.queue.submit([encoder.finish()]);
            if self.tracer.stats().accumulated_samples >= samples { break; }
        }
        self.read_image(self.tracer.stats().size.0)
    }

    fn read_image(&self, size: u32) -> Vec<Vec3> {
        self.read::<[f32; 4]>(self.tracer.accumulation_buffer(), size)
            .iter()
            .map(|sum| Vec3::new(sum[0], sum[1], sum[2]) / sum[3])
            .collect()
    }

    fn gbuffer(&self, size: u32) -> Vec<Texel> { self.read(self.tracer.gbuffer_buffer(), size) }

    /// One `T` per pixel from the front of `buffer`.
    fn read<T: bytemuck::Pod>(&self, buffer: &wgpu::Buffer, size: u32) -> Vec<T> {
        let bytes = size as u64 * size as u64 * size_of::<T>() as u64;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, bytes);
        self.queue.submit([encoder.finish()]);
        staging.slice(..).map_async(wgpu::MapMode::Read, |result| result.expect("map"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let mapped = staging.slice(..).get_mapped_range().expect("mapped");
        bytemuck::pod_collect_to_vec(&mapped)
    }
}

/// `GBuffer` in the shader.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Texel {
    normal: u32,
    depth: f32,
    albedo_roughness: u32,
    object_id: u32,
    motion: [f32; 2],
    previous_depth: f32,
    _specular_f0: u32,
    specular_motion: u32,
    moving_shadow: f32,
}

impl Texel {
    fn albedo(&self) -> Vec3 {
        let [r, g, b, _] = self.albedo_roughness.to_le_bytes().map(|v| (v as f32 / 255.0).powi(2));
        Vec3::new(r, g, b)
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

fn solid_glass(color: Vec3) -> Material {
    Material { base_color: color, is_glass: true, roughness: 0.0, ior: 1.5, ..Material::default() }
}

/// Light on a white floor seen from above, in units of what falls there without
/// anything in the way.
fn light_on_floor(harness: &mut Harness, settings: &RaytracingSettings, light: impl Fn(&mut Scene), object: Option<(PrimitiveShape, Vec3, Vec3, Material)>, look_at: Vec3, fov: f32) -> Vec<Vec3> {
    let mut render = |object: Option<(PrimitiveShape, Vec3, Vec3, Material)>| {
        let mut scene = Scene::new(0.0, look_at + Vec3::Y * 5.0, look_at, fov);
        scene.add(PrimitiveShape::Plane, Vec3::new(40.0, 0.0, 40.0), Vec3::ZERO, Quat::IDENTITY, matte(0.8));
        light(&mut scene);
        if let Some((shape, size, position, material)) = object { scene.add(shape, size, position, Quat::IDENTITY, material); }
        harness.render(&scene, settings, 48, 256)
    };
    let open = render(None);
    render(object).iter().zip(&open).map(|(lit, open)| *lit / open.max(Vec3::splat(1.0e-6))).collect()
}

#[test]
fn photons_carry_light_through_flat_glass_unchanged() {
    let Some(mut harness) = Harness::new() else { return };
    let settings = RaytracingSettings { caustics: true, ..exact(1) };
    // The camera looks past the slab, which the light crosses at an angle.
    let slanted = Vec3::new(1.0, -1.0, 0.0).normalize();
    let slab = |color| Some((PrimitiveShape::Cube, Vec3::new(3.0, 0.4, 3.0), Vec3::new(-3.0, 2.8, 0.0), solid_glass(color)));
    let seen = Vec3::new(-0.1, 0.0, 0.0);
    // Both faces reflect 5.0% at this angle, and light goes back and forth inside.
    let passes = |light: Vec3| light * (1.0 - 0.0502) / (1.0 + 0.0502);
    for color in [Vec3::ONE, Vec3::new(0.9, 0.4, 0.1)] {
        let lit = light_on_floor(&mut harness, &settings, |scene| scene.sun(slanted, 3.0), slab(color), seen, 3.0);
        let average = lit.iter().copied().sum::<Vec3>() / lit.len() as f32;
        let expected = passes(color);
        for channel in 0..3 { assert_close(average[channel], expected[channel], 0.06, "light through colored glass"); }
    }
}

#[test]
fn a_glass_ball_gathers_light_into_a_bright_spot() {
    let Some(mut harness) = Harness::new() else { return };
    let ball = || Some((PrimitiveShape::Sphere, Vec3::splat(1.0), Vec3::new(-2.0, 0.8, 0.0), solid_glass(Vec3::ONE)));
    let lamp = Vec3::new(-6.0, 4.8, 0.0);
    // Straight on from the lamp through the ball to the floor.
    let spot = Vec3::new(-1.2, 0.0, 0.0);
    let lights: [(&str, Box<dyn Fn(&mut Scene)>); 3] = [
        ("sun", Box::new(|scene| scene.sun(Vec3::new(1.0, -1.0, 0.0), 3.0))),
        ("point light", Box::new(move |scene| {
            let light = PointLight { intensity: 60.0, shadow_mode: ShadowMode::Soft, ..PointLight::default() };
            scene.engine.spawn_actor("lamp").with(Transform { translation: lamp, ..Transform::default() }).with(light).build();
        })),
        ("spot light", Box::new(move |scene| {
            let light = SpotLight { direction: Vec3::new(1.0, -1.0, 0.0), intensity: 60.0, inner_cone_angle: 0.3, outer_cone_angle: 0.31, shadow_mode: ShadowMode::Soft, ..SpotLight::default() };
            scene.engine.spawn_actor("lamp").with(Transform { translation: lamp, ..Transform::default() }).with(light).build();
        })),
    ];
    for (name, light) in lights {
        let brightest = |lit: Vec<Vec3>| lit.iter().map(|light| light.x).fold(0.0, f32::max);
        let without = brightest(light_on_floor(&mut harness, &exact(1), &*light, ball(), spot, 14.0));
        assert!(without < 1.05, "{name} without photons: {without}");

        let settings = RaytracingSettings { caustics: true, ..exact(1) };
        let lit = light_on_floor(&mut harness, &settings, &*light, ball(), spot, 14.0);
        // Its light doesn't come from nowhere, but from the shadow around it. Some
        // leaves the picture.
        let total = lit.iter().map(|light| light.x).sum::<f32>() / lit.len() as f32;
        assert!((0.5..1.0).contains(&total), "{name}: the floor has {total} of its light");
        let (spot, shadow) = (brightest(lit.clone()), lit.iter().map(|light| light.x).fold(f32::MAX, f32::min));
        assert!(spot > 3.0, "{name}: the brightest point has {spot}");
        assert!(shadow < 0.3, "{name}: the darkest point has {shadow}");
    }
}

/// How much of the light off a mirror floor `size` wide arrives at each bright point of
/// a ball above it.
fn mirrored_light_on_a_ball(harness: &mut Harness, size: f32, settings: &RaytracingSettings, frames: u32) -> Vec<f32> {
    let ball = Vec3::new(3.0, 1.5, -4.0);
    let scene = |floor: Option<Material>| {
        let mut scene = Scene::new(0.0, ball + Vec3::new(-1.6, -1.0, 1.6), ball, 24.0);
        scene.add(PrimitiveShape::Sphere, Vec3::splat(1.0), ball, Quat::IDENTITY, matte(0.8));
        scene.sun(Vec3::new(1.0, -1.0, 0.5), 3.0);
        match floor {
            Some(mirror) => scene.add(PrimitiveShape::Plane, Vec3::new(size, 0.0, size), Vec3::new(3.0, 0.0, -4.0), Quat::IDENTITY, mirror),
            // Shines from where one sees the sun in the mirror.
            None => scene.sun(Vec3::new(1.0, 1.0, 0.5), 3.0),
        }
        scene
    };
    let expected = harness.render(&scene(None), &exact(1), 64, 64);
    let mirror = scene(Some(Material { base_color: Vec3::ONE, metallic: 1.0, roughness: 0.0, ..Material::default() }));
    let settings = RaytracingSettings { caustics: true, ..settings.clone() };
    let samples = if settings.mode == RaytracingMode::Raw { 1 } else { 64 };
    let lit = (0..frames).map(|_| harness.render(&mirror, &settings, 64, samples)).last().unwrap();
    // Leaves out the dim edge, and what is behind the ball.
    let bright = expected.iter().map(|light| light.x).fold(0.0, f32::max) * 0.4;
    lit.iter().zip(&expected).filter(|(_, expected)| expected.x > bright).map(|(lit, expected)| lit.x / expected.x).collect()
}

#[test]
fn all_mirrored_sunlight_reaches_a_curved_surface() {
    let Some(mut harness) = Harness::new() else { return };
    let shares = mirrored_light_on_a_ball(&mut harness, 12.0, &exact(1), 1);
    let share = shares.iter().sum::<f32>() / shares.len() as f32;
    assert_close(share, 1.0, 0.05, "light off the mirror, over that of a second sun");
}

#[test]
fn photons_find_the_part_of_a_large_mirror_that_matters() {
    let Some(mut harness) = Harness::new() else { return };
    // Spread evenly, the ball would get one photon in a thousand.
    let shares = mirrored_light_on_a_ball(&mut harness, 60.0, &raw(1), 16);
    let share = shares.iter().sum::<f32>() / shares.len() as f32;
    let off = shares.iter().map(|share| (share - 1.0).abs()).sum::<f32>() / shares.len() as f32;
    assert_close(share, 1.0, 0.05, "light off the mirror, over that of a second sun");
    assert!(off < 0.1, "a point is {off} off on average");
}

#[test]
fn photons_from_a_glowing_panel_match_brute_force() {
    let Some(mut harness) = Harness::new() else { return };
    let render = |harness: &mut Harness, cells: u32, settings: &RaytracingSettings, samples: u32| {
        // Seen from the side, at the spot below the ball.
        let mut scene = Scene::new(0.0, Vec3::new(3.0, 1.6, 0.0), Vec3::new(0.15, 0.0, 0.0), 16.0);
        scene.add(PrimitiveShape::Plane, Vec3::new(10.0, 0.0, 10.0), Vec3::ZERO, Quat::IDENTITY, matte(0.8));
        scene.add(PrimitiveShape::Sphere, Vec3::splat(1.0), Vec3::new(0.0, 0.9, 0.0), Quat::IDENTITY, solid_glass(Vec3::new(1.0, 0.6, 0.3)));
        let point = |x: u32, z: u32| Vec3::new(x as f32 / cells as f32 - 0.5, 0.0, z as f32 / cells as f32 - 0.5) * 2.0;
        let mut corners = Vec::new();
        for (x, z) in (0..cells).flat_map(|x| (0..cells).map(move |z| (x, z))) {
            let [a, b, c, d] = [point(x, z), point(x + 1, z), point(x + 1, z + 1), point(x, z + 1)];
            corners.extend([a, b, c, a, c, d]);
        }
        let vertices = corners.iter().map(|corner| MeshVertex { position: *corner, normal: Vec3::NEG_Y, ..MeshVertex::default() }).collect();
        let panel = MeshAsset { name: "panel".into(), vertices, indices: (0..corners.len() as u32).collect(), ..MeshAsset::default() };
        let mesh = scene.engine.get_resource_mut::<RenderAssets>().unwrap().insert_mesh(panel);
        scene.engine
            .spawn_actor("panel")
            .with(Transform { translation: Vec3::new(0.0, 4.0, 0.0), ..Transform::default() })
            .bundle(RenderBundle {
                shape: Shape::default(),
                material: Material { base_color: Vec3::ZERO, emissive: Vec3::splat(6.0), ..Material::default() },
                renderable: Renderable { visible: true, mesh: Some(mesh), ..Renderable::default() },
            })
            .build();
        let pixels = harness.render(&scene, settings, 24, samples);
        // In blocks of 4 by 4, to have less noise.
        let block = |index: u32| {
            let (x, y) = (index % 6 * 4, index / 6 * 4);
            (0..16).map(|i| pixels[((y + i / 4) * 24 + x + i % 4) as usize]).sum::<Vec3>() / 16.0
        };
        (0..36).map(block).collect::<Vec<Vec3>>()
    };
    // Too many triangles to aim at, so only paths that hit them by chance count.
    let expected = render(&mut harness, 370, &exact(6), 24_000);
    let photons = render(&mut harness, 1, &RaytracingSettings { caustics: true, ..exact(6) }, 640);
    let without = render(&mut harness, 1, &exact(6), 640);
    let difference = |blocks: &[Vec3]| {
        let sum: f32 = blocks.iter().zip(&expected).map(|(block, expected)| (*block - *expected).length() / expected.length()).sum();
        sum / blocks.len() as f32
    };
    let (photons, without) = (difference(&photons), difference(&without));
    assert!(photons < 0.05, "photons are {photons} off");
    assert!(without > 0.3, "and the picture has nothing to show, as without them it is only {without} off");
}

#[test]
fn the_sun_of_a_sky_is_seen_but_lights_nothing_twice() {
    let Some(mut harness) = Harness::new() else { return };
    let to_sun = Vec3::new(0.0, 1.0, -1.0).normalize();
    let scene = |target: Vec3, tint: f32| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 2.0, 0.0) + target, 0.1);
        scene.add(PrimitiveShape::Plane, Vec3::new(10.0, 0.0, 10.0), Vec3::ZERO, Quat::IDENTITY, matte(0.8));
        scene.sun(-to_sun, 3.0);
        let light = scene.engine.raw_world().query::<DirectionalLight>().into_iter().find(|(_, light)| light.intensity > 0.0);
        let light = light.map(|(entity, _)| entity);
        let night = CubemapAsset::from_faces_rgba8("night", 1, std::array::from_fn(|_| vec![0, 0, 0, 255])).unwrap();
        let primary = scene.engine.get_resource_mut::<RenderAssets>().unwrap().insert_cubemap(night);
        let sun = SkySun { light, tint: Vec3::splat(tint), angular_radius: 0.05 };
        scene.engine.insert_resource(EnvironmentCubemap {
            enabled: true,
            primary: Some(primary),
            sun: Some(sun),
            ..EnvironmentCubemap::default()
        });
        scene
    };
    let disc = mean(&harness.render(&scene(to_sun, 1.0), &exact(3), 8, 8));
    assert_close(disc, 25.0, 0.01, "the sun");
    assert_eq!(mean(&harness.render(&scene(Vec3::Y, 1.0), &exact(3), 8, 8)), 0.0, "next to the sun");

    let floor = Vec3::new(0.0, -1.0, 0.2).normalize();
    let expected = 3.0 * bsdf_cos(0.8, 1.0, Vec3::Y, -floor, to_sun);
    assert_close(mean(&harness.render(&scene(floor, 1.0), &exact(3), 8, 64)), expected, 0.01, "the floor");
    assert_close(mean(&harness.render(&scene(floor, 0.5), &exact(3), 8, 64)), expected * 0.5, 0.01, "through thick air");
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
fn a_strong_sun_lights_the_shade_as_much_as_a_weak_one() {
    let Some(mut harness) = Harness::new() else { return };
    // The underside of a roof, lit by the sunny floor next to its shadow.
    let mut shade = |intensity: f32| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.5, 0.0), Vec3::Y * 2.0, 40.0);
        scene.add(PrimitiveShape::Plane, Vec3::new(10.0, 0.0, 10.0), Vec3::ZERO, Quat::IDENTITY, matte(0.8));
        scene.add(PrimitiveShape::Cube, Vec3::new(3.0, 0.1, 3.0), Vec3::Y * 2.0, Quat::IDENTITY, matte(0.8));
        scene.sun(Vec3::new(1.0, -1.0, 0.0), intensity);
        mean(&harness.render(&scene, &RaytracingSettings::default(), 16, 256)) / intensity
    };
    let weak = shade(1.0);
    assert!(weak > 0.01, "{weak}");
    assert_close(shade(1000.0), weak, 0.01, "shade under a strong sun");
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
fn thin_glass_does_not_bend_what_is_behind_it() {
    let Some(mut harness) = Harness::new() else { return };
    let mut seen_through = |thin_glass| {
        let side = Vec3::X * 0.6;
        let mut scene = Scene::new(0.0, side + Vec3::Z * 4.0, side, 0.5);
        let glass = Material { base_color: Vec3::ONE, is_glass: true, thin_glass, roughness: 0.0, ..Material::default() };
        scene.add(PrimitiveShape::Sphere, Vec3::splat(2.0), Vec3::ZERO, Quat::IDENTITY, glass);
        let lamp = Material { emissive: Vec3::ONE, base_color: Vec3::ZERO, ..Material::default() };
        scene.add(PrimitiveShape::Cube, Vec3::splat(0.4), side - Vec3::Z * 3.0, Quat::IDENTITY, lamp);
        mean(&harness.render(&scene, &exact(8), 8, 256))
    };
    assert!(seen_through(true) > 0.75, "a lamp straight behind thin glass should stay in sight");
    assert!(seen_through(false) < 0.05, "a solid ball should bend the view past the lamp");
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
        ..TextureAsset::default()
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

/// Snow that is walked through changes its meshes all the time.
#[test]
fn a_mesh_that_changes_leaves_no_copies() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO, 5.0);
    // A strip of `pieces` that glows, at a height.
    let strip = |pieces: u32, y: f32| MeshAsset {
        name: "strip".into(),
        vertices: (0..=pieces)
            .flat_map(|i| [-1.0, 1.0].map(|side| MeshVertex {
                position: Vec3::new(i as f32 / pieces as f32 * 4.0 - 2.0, y + side, 0.0),
                normal: Vec3::Z,
                ..MeshVertex::default()
            }))
            .collect(),
        indices: (0..pieces).flat_map(|i| [0, 2, 1, 1, 2, 3].map(|corner| i * 2 + corner)).collect(),
        revision: 0,
    };
    scene.engine.insert_resource(RenderAssets::default());
    let mesh = scene.engine.get_resource_mut::<RenderAssets>().unwrap().insert_mesh(strip(1, 0.0));
    scene
        .engine
        .spawn_actor("strip")
        .with(Transform::default())
        .with(Renderable { mesh: Some(mesh), visible: true, ..Renderable::default() })
        .with(Material { base_color: Vec3::ZERO, emissive: Vec3::splat(2.0), ..Material::default() })
        .build();
    for step in 0..100 {
        // Of the same size at times, and out of sight every third time.
        let shown = step % 3 != 0;
        let changed = strip(1 + step / 2 % 7, if shown { 0.0 } else { 50.0 });
        scene.engine.get_resource_mut::<RenderAssets>().unwrap().set_mesh(mesh, changed);
        let seen = center(&harness.render(&scene, &exact(0), 8, 1), 8);
        assert_close(seen, if shown { 2.0 } else { 0.0 }, 0.001, "the changed mesh");
    }
    let Some(report) = harness.device.generate_allocator_report() else { return };
    let copies = report.allocations.iter().filter(|allocation| allocation.name == "vetrace_raytracing mesh").count();
    assert!(copies <= 2, "{copies} copies of one mesh");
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

fn raw(max_bounces: u32) -> RaytracingSettings { RaytracingSettings { mode: RaytracingMode::Raw, ..exact(max_bounces) } }

/// Pixels a world-space offset covers, `distance` in front of the camera.
fn pixels(offset: f32, distance: f32, size: u32, fov_degrees: f32) -> f32 {
    offset / distance * (size as f32 / 2.0) / (fov_degrees.to_radians() / 2.0).tan()
}

fn assert_motion(texel: &Texel, expected: [f32; 2], what: &str) {
    let [x, y] = texel.motion;
    assert!((x - expected[0]).abs() < 0.02 && (y - expected[1]).abs() < 0.02, "{what}: {x}, {y} not {expected:?}");
}

#[test]
fn the_gbuffer_describes_the_surface_behind_each_pixel() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 40.0);
    let material = Material { base_color: Vec3::new(0.8, 0.5, 0.1), roughness: 0.6, ..Material::default() };
    scene.add(PrimitiveShape::Cube, Vec3::ONE, Vec3::ZERO, Quat::IDENTITY, material);
    harness.render(&scene, &raw(1), 16, 1);
    let texels = harness.gbuffer(16);
    let centre = &texels[8 * 16 + 8];
    assert_close(centre.depth, 3.5, 0.001, "depth of the near face");
    assert_close(centre.previous_depth, 3.5, 0.001, "previous depth");
    assert!((centre.albedo() - Vec3::new(0.8, 0.5, 0.1)).abs().max_element() < 0.01, "{}", centre.albedo());
    assert_close((centre.albedo_roughness >> 24) as f32 / 255.0, 0.6, 0.01, "roughness");
    // Octahedral +Z is the middle of the square.
    assert_eq!(centre.normal, 0);
    assert!(centre.object_id != 0 && centre.object_id >> 31 == 0);
    assert_eq!((texels[0].object_id, texels[0].depth), (0, 0.0), "sky");
}

#[test]
fn split_signals_add_up_to_the_image() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.3, Vec3::new(0.0, 2.0, 5.0), Vec3::ZERO, 45.0);
    let floor = Material { base_color: Vec3::new(0.7, 0.4, 0.2), roughness: 0.5, ..Material::default() };
    scene.add(PrimitiveShape::Plane, Vec3::new(8.0, 0.0, 8.0), Vec3::ZERO, Quat::IDENTITY, floor);
    let metal = Material { base_color: Vec3::splat(0.9), metallic: 1.0, roughness: 0.2, ..Material::default() };
    scene.add(PrimitiveShape::Sphere, Vec3::splat(1.2), Vec3::new(-1.2, 0.6, 0.0), Quat::IDENTITY, metal);
    let glass = Material { is_glass: true, roughness: 0.0, alpha: 0.3, ..Material::default() };
    scene.add(PrimitiveShape::Sphere, Vec3::splat(1.0), Vec3::new(0.4, 0.5, 1.0), Quat::IDENTITY, glass);
    let lamp = Material { emissive: Vec3::splat(4.0), ..Material::default() };
    scene.add(PrimitiveShape::Cube, Vec3::splat(0.6), Vec3::new(1.4, 1.2, 0.0), Quat::IDENTITY, lamp);
    scene.sun(Vec3::new(0.3, -1.0, -0.2), 2.0);
    let size = 64;
    let image = harness.render(&scene, &raw(4), size, 1);
    let texels = harness.gbuffer(size);
    let signals = harness.read::<[[f32; 4]; 3]>(harness.tracer.signal_buffer(), size);
    let rgb = |v: [f32; 4]| Vec3::new(v[0], v[1], v[2]);
    let (mut checked, mut diffuse_total, mut specular_total, mut emission_total) = (0, 0.0, 0.0, 0.0);
    for y in 1..size - 1 {
        for x in 1..size - 1 {
            let at = |x: u32, y: u32| (y * size + x) as usize;
            let i = at(x, y);
            // The samples are jittered and the G-buffer is not, so their
            // surfaces only surely agree away from silhouettes.
            let inside = [at(x - 1, y), at(x + 1, y), at(x, y - 1), at(x, y + 1)]
                .iter()
                .all(|&n| texels[n].object_id == texels[i].object_id);
            if !inside { continue; }
            let [diffuse, specular, emission] = signals[i].map(rgb);
            let rebuilt = diffuse * texels[i].albedo() + specular + emission;
            assert!((rebuilt - image[i]).abs().max_element() <= 0.02 * image[i].max_element() + 0.002,
                "pixel {x},{y}: {rebuilt} is not {}", image[i]);
            checked += 1;
            diffuse_total += diffuse.element_mean();
            specular_total += specular.element_mean();
            emission_total += emission.element_mean();
        }
    }
    assert!(checked > 2000, "{checked}");
    assert!(diffuse_total > 0.0 && specular_total > 0.0 && emission_total > 0.0);
}

#[test]
fn motion_vectors_follow_the_camera_and_objects() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.5, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 40.0);
    scene.add(PrimitiveShape::Cube, Vec3::ONE, Vec3::new(-20.0, 0.0, 0.0), Quat::IDENTITY, matte(0.5));
    let bystander = scene.engine.find_actor_by_name("object").unwrap();
    scene
        .engine
        .spawn_actor("mover")
        .with(Transform::default())
        .bundle(RenderBundle {
            shape: Shape { primitive: PrimitiveShape::Cube, size: Vec3::ONE },
            material: matte(0.5),
            renderable: Renderable { visible: true, ..Renderable::default() },
        })
        .build();
    let mover = scene.engine.find_actor_by_name("mover").unwrap().entity();
    let size = 32;
    let (centre, corner) = ((16 * size + 16) as usize, 0);
    let settings = raw(1);
    let texels = |harness: &mut Harness, scene: &Scene| {
        harness.render(scene, &settings, size, 1);
        harness.gbuffer(size)
    };
    let move_to = |scene: &mut Scene, x: f32| {
        scene.engine.raw_world_mut().get_mut::<Transform>(mover).unwrap().translation.x = x;
        vetrace_core::systems::hierarchy::propagate_global_transforms(&mut scene.engine);
    };

    let first = texels(&mut harness, &scene);
    assert_motion(&first[centre], [0.0, 0.0], "nothing has a past yet");

    move_to(&mut scene, 0.1);
    let moved = texels(&mut harness, &scene);
    assert_motion(&moved[centre], [-pixels(0.1, 3.5, size, 40.0), 0.0], "object moved right");
    assert_eq!(moved[centre].object_id, first[centre].object_id);
    assert_motion(&moved[corner], [0.0, 0.0], "sky");
    assert_motion(&texels(&mut harness, &scene)[centre], [0.0, 0.0], "object stopped");

    // Removing an earlier object moves this one to another TLAS slot.
    bystander.despawn(&mut scene.engine);
    scene.engine.flush_commands();
    move_to(&mut scene, 0.2);
    let shifted = texels(&mut harness, &scene);
    assert_motion(&shifted[centre], [-pixels(0.1, 3.5, size, 40.0), 0.0], "after a despawn");

    let camera = scene.engine.get_resource_mut::<Camera>().unwrap();
    (camera.position.x, camera.target.x) = (0.1, 0.1);
    let panned = texels(&mut harness, &scene);
    assert_motion(&panned[centre], [pixels(0.1, 3.5, size, 40.0), 0.0], "camera moved right");
    assert_motion(&panned[corner], [0.0, 0.0], "moving sideways leaves the sky in place");

    move_to(&mut scene, 0.3);
    harness.tracer.reset_history();
    assert_motion(&texels(&mut harness, &scene)[centre], [0.0, 0.0], "history was cleared");
}

#[test]
fn skinned_meshes_report_motion_from_their_previous_pose() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.5, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 40.0);
    let vertices = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, y)| MeshVertex { position: Vec3::new(x, y, 0.0), normal: Vec3::Z, weights: [1.0, 0.0, 0.0, 0.0], ..MeshVertex::default() });
    let mesh = scene.engine.get_resource_mut::<RenderAssets>().unwrap().insert_mesh(MeshAsset {
        name: "card".into(),
        vertices: vertices.to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
        revision: 0,
    });
    scene
        .engine
        .spawn_actor("card")
        .with(Transform::default())
        .with(ObjMesh { mesh, material: None, submesh_entities: Vec::new() })
        .with(matte(0.5))
        .with(Renderable { visible: true, ..Renderable::default() })
        .build();
    let size = 32;
    let centre = (16 * size + 16) as usize;
    let settings = raw(1);
    let mut motion = |harness: &mut Harness, scene: &Scene, pose: f32| {
        let mut frame = build_render_frame(&scene.engine);
        let card = frame.objects.iter_mut().find(|object| object.mesh == Some(mesh)).expect("card");
        card.skin = Some(RenderSkin { joint_matrices: vec![Mat4::from_translation(Vec3::X * pose)].into() });
        // Extraction folds the pose into the revision.
        card.geometry_revision = u64::from(pose.to_bits());
        harness.render_frame(scene, &frame, &settings, size, 1);
        harness.gbuffer(size)[centre]
    };
    let step = [-pixels(0.1, 4.0, size, 40.0), 0.0];

    assert_motion(&motion(&mut harness, &scene, 0.0), [0.0, 0.0], "first pose");
    assert_motion(&motion(&mut harness, &scene, 0.1), step, "second pose");
    assert_motion(&motion(&mut harness, &scene, 0.2), step, "third pose");
    assert_motion(&motion(&mut harness, &scene, 0.2), [0.0, 0.0], "pose held");

    // Enough new meshes to make the shared buffers repack, once while the pose
    // changes and once while it does not.
    for (batch, pose) in [(0, 0.3), (1, 0.3)] {
        for i in 0..40 {
            let radius = 0.5 + (batch * 40 + i) as f32 * 0.013;
            let position = Vec3::new(50.0 + i as f32 * 3.0, batch as f32 * 3.0, 0.0);
            scene.add(PrimitiveShape::Sphere, Vec3::splat(radius), position, Quat::IDENTITY, matte(0.5));
        }
        let expected = if batch == 0 { step } else { [0.0, 0.0] };
        assert_motion(&motion(&mut harness, &scene, pose), expected, "across a repack");
    }
    assert_motion(&motion(&mut harness, &scene, 0.4), step, "after the repacks");
}

fn denoised(max_bounces: u32) -> RaytracingSettings {
    RaytracingSettings { mode: RaytracingMode::Denoised, ..exact(max_bounces) }
}

/// A grey floor and ball in front of a dim sky, lit by a small bright panel
/// that makes single samples very noisy.
fn noisy_room() -> (Scene, vetrace_core::Actor) {
    let mut scene = Scene::new(0.05, Vec3::new(0.0, 2.5, 4.5), Vec3::ZERO, 45.0);
    scene.add(PrimitiveShape::Plane, Vec3::new(20.0, 0.0, 20.0), Vec3::ZERO, Quat::IDENTITY, matte(0.6));
    let lamp = Material { base_color: Vec3::ZERO, emissive: Vec3::splat(30.0), double_sided: true, ..Material::default() };
    scene.add(PrimitiveShape::Plane, Vec3::new(0.6, 0.0, 0.6), Vec3::new(1.0, 2.5, 0.0), Quat::IDENTITY, lamp);
    scene
        .engine
        .spawn_actor("ball")
        .with(Transform { translation: Vec3::new(-1.0, 0.5, 0.0), ..Transform::default() })
        .bundle(RenderBundle {
            shape: Shape { primitive: PrimitiveShape::Sphere, size: Vec3::ONE },
            material: matte(0.02),
            renderable: Renderable { visible: true, ..Renderable::default() },
        })
        .build();
    let ball = scene.engine.find_actor_by_name("ball").unwrap();
    (scene, ball)
}

/// Mean absolute difference after clipping to what a screen can show.
fn difference(a: &[Vec3], b: &[Vec3]) -> f32 {
    let clip = |v: &Vec3| v.min(Vec3::ONE);
    a.iter().zip(b).map(|(a, b)| (clip(a) - clip(b)).abs().element_mean()).sum::<f32>() / a.len() as f32
}

#[test]
fn denoising_a_still_scene_approaches_the_reference() {
    let Some(mut harness) = Harness::new() else { return };
    let (scene, _) = noisy_room();
    let size = 64;
    let reference = harness.render(&scene, &exact(3), size, 2048);
    let single = harness.render(&scene, &raw(3), size, 1);
    let mut image = Vec::new();
    for _ in 0..32 { image = harness.render(&scene, &denoised(3), size, 1); }
    let (before, after) = (difference(&single, &reference), difference(&image, &reference));
    assert!(after < 0.3 * before, "denoised is {after} from the reference, one sample {before}");
    assert_close(mean(&image), mean(&reference), 0.08, "brightness");
}

#[test]
fn half_transparent_layers_add_no_noise_for_dlss() {
    let Some(mut harness) = Harness::new() else { return };
    let size = 32;
    harness.tracer.set_upscaling(Some((size, size)));
    let mut noise = |panes: &[(f32, f32)]| {
        let mut scene = Scene::new(1.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 20.0);
        scene.add(PrimitiveShape::Cube, Vec3::new(400.0, 400.0, 0.1), Vec3::new(0.0, 0.0, -100.0), Quat::IDENTITY, matte(0.2));
        let mut color = 0.2;
        for (z, pane_color) in panes {
            let pane = Material { alpha: 0.25, alpha_mode: AlphaMode::Blend, double_sided: false, ..matte(*pane_color) };
            scene.add(PrimitiveShape::Cube, Vec3::new(3.0, 3.0, 0.01), Vec3::new(0.0, 0.0, *z), Quat::IDENTITY, pane);
            color = color * 0.75 + pane_color * 0.25;
        }
        let image = harness.render(&scene, &RaytracingSettings { mode: RaytracingMode::Dlss, ..exact(3) }, size, 1);
        // The picture is divided by this, so it has to show the panes too.
        for texel in harness.gbuffer(size) { assert_close(texel.albedo().x, color, 0.03, "blended color"); }
        let average = mean(&image);
        image.iter().map(|pixel| (pixel.x - average).abs()).sum::<f32>() / image.len() as f32 / average
    };
    let (without, with) = (noise(&[]), noise(&[(-1.0, 0.4), (0.0, 0.9), (1.0, 0.6)]));
    assert!(with < without * 1.1, "noise {with}, and {without} without panes");
}

#[test]
fn denoising_keeps_the_color_of_half_transparent_things() {
    let Some(mut harness) = Harness::new() else { return };
    for behind in [0.8, 0.0] {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 20.0);
        let upright = Quat::from_rotation_x(PI / 2.0);
        scene.add(PrimitiveShape::Plane, Vec3::splat(8.0), Vec3::new(0.0, 0.0, -1.0), upright, matte(behind));
        let pane = Material { alpha: 0.4, alpha_mode: AlphaMode::Blend, base_color: Vec3::new(0.8, 0.1, 0.05), roughness: 1.0, ..Material::default() };
        scene.add(PrimitiveShape::Plane, Vec3::splat(6.0), Vec3::ZERO, upright, pane);
        scene.sun(Vec3::new(0.0, 0.0, -1.0), 3.0);
        let average = |pixels: &[Vec3]| pixels.iter().copied().sum::<Vec3>() / pixels.len() as f32;
        let expected = average(&harness.render(&scene, &exact(2), 32, 256));
        let mut image = Vec::new();
        for _ in 0..32 { image = harness.render(&scene, &denoised(2), 32, 1); }
        let seen = average(&image);
        assert!((seen - expected).abs().max_element() < 0.08 * expected.max_element(), "before {behind}: {seen} instead of {expected}");
    }
}

#[test]
fn a_moving_object_leaves_no_trail() {
    let Some(mut harness) = Harness::new() else { return };
    let (mut scene, ball) = noisy_room();
    let size = 64;
    let mut image = Vec::new();
    for frame in 0..=40 {
        ball.set_position(&mut scene.engine, Vec3::new(-1.5 + frame as f32 * 0.06, 0.5, 0.0)).unwrap();
        vetrace_core::systems::hierarchy::propagate_global_transforms(&mut scene.engine);
        image = harness.render(&scene, &denoised(3), size, 1);
    }
    let surfaces = harness.gbuffer(size);
    let reference = harness.render(&scene, &exact(3), size, 2048);
    // Where the ball was a few frames ago and now the floor shows again.
    ball.set_position(&mut scene.engine, Vec3::new(-1.5 + 20.0 * 0.06, 0.5, 0.0)).unwrap();
    vetrace_core::systems::hierarchy::propagate_global_transforms(&mut scene.engine);
    harness.render(&scene, &raw(0), size, 1);
    let earlier = harness.gbuffer(size);
    let floor = surfaces[(size * size - 1) as usize].object_id;
    let vacated: Vec<usize> = (0..(size * size) as usize)
        .filter(|&i| earlier[i].object_id != floor && earlier[i].object_id != 0 && surfaces[i].object_id == floor)
        .collect();
    assert!(vacated.len() > 30, "only {} pixels vacated", vacated.len());
    let pick = |pixels: &[Vec3]| vacated.iter().map(|&i| pixels[i]).collect::<Vec<_>>();
    let (shown, truth) = (pick(&image), pick(&reference));
    assert_close(mean(&shown), mean(&truth), 0.15, "floor the ball has left");
}

#[test]
fn a_light_switching_off_fades_quickly() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 3.0, 4.0), Vec3::ZERO, 40.0);
    scene.add(PrimitiveShape::Plane, Vec3::new(20.0, 0.0, 20.0), Vec3::ZERO, Quat::IDENTITY, matte(0.6));
    scene.sun(Vec3::new(0.3, -1.0, 0.0), 3.0);
    let mut lit = Vec::new();
    for _ in 0..24 { lit = harness.render(&scene, &denoised(1), 32, 1); }
    let lights = scene.engine.raw_world().query::<DirectionalLight>().into_iter().map(|(entity, _)| entity).collect::<Vec<_>>();
    for entity in lights { scene.engine.raw_world_mut().get_mut::<DirectionalLight>(entity).unwrap().intensity = 0.0; }
    let mut after = Vec::new();
    for _ in 0..4 { after = harness.render(&scene, &denoised(1), 32, 1); }
    assert!(mean(&after) < 0.05 * mean(&lit), "{} of {} left", mean(&after), mean(&lit));

    // A reset drops the history at once.
    let lights = scene.engine.raw_world().query::<DirectionalLight>().into_iter().map(|(entity, _)| entity).collect::<Vec<_>>();
    for entity in &lights { scene.engine.raw_world_mut().get_mut::<DirectionalLight>(*entity).unwrap().intensity = 3.0; }
    for _ in 0..8 { harness.render(&scene, &denoised(1), 32, 1); }
    for entity in &lights { scene.engine.raw_world_mut().get_mut::<DirectionalLight>(*entity).unwrap().intensity = 0.0; }
    harness.tracer.reset_history();
    assert_eq!(mean(&harness.render(&scene, &denoised(1), 32, 1)), 0.0);
}

/// A closed room with a lamp, in which light bounces many times.
fn closed_room() -> Scene {
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 1.5, 1.9), Vec3::new(0.0, 1.2, 0.0), 80.0);
    let walls = [
        (Vec3::new(4.0, 0.2, 4.0), Vec3::new(0.0, -0.1, 0.0)),
        (Vec3::new(4.0, 0.2, 4.0), Vec3::new(0.0, 3.1, 0.0)),
        (Vec3::new(4.0, 3.0, 0.2), Vec3::new(0.0, 1.5, -2.1)),
        (Vec3::new(4.0, 3.0, 0.2), Vec3::new(0.0, 1.5, 2.1)),
        (Vec3::new(0.2, 3.0, 4.0), Vec3::new(-2.1, 1.5, 0.0)),
        (Vec3::new(0.2, 3.0, 4.0), Vec3::new(2.1, 1.5, 0.0)),
    ];
    for (size, position) in walls { scene.add(PrimitiveShape::Cube, size, position, Quat::IDENTITY, matte(0.7)); }
    scene.add(PrimitiveShape::Cube, Vec3::splat(0.8), Vec3::new(-0.8, 0.4, -0.8), Quat::IDENTITY, matte(0.7));
    let lamp = Material { base_color: Vec3::ZERO, emissive: Vec3::splat(5.0), ..Material::default() };
    scene.add(PrimitiveShape::Cube, Vec3::new(1.0, 0.1, 1.0), Vec3::new(0.0, 2.95, 0.0), Quat::IDENTITY, lamp);
    scene
}

#[test]
fn remembered_light_is_as_bright_as_followed_light() {
    let Some(mut harness) = Harness::new() else { return };
    let scene = closed_room();
    let size = 96;
    let reference = harness.render(&scene, &exact(16), size, 512);
    // What DLSS is given has no filter that hides mistakes.
    harness.tracer.set_upscaling(Some((size, size)));
    let mut average = |light_cache| {
        let settings = RaytracingSettings { mode: RaytracingMode::Dlss, light_cache, ..exact(4) };
        for _ in 0..60 { harness.render(&scene, &settings, size, 1); }
        let mut sum = vec![Vec3::ZERO; (size * size) as usize];
        for _ in 0..60 {
            for (sum, pixel) in sum.iter_mut().zip(harness.render(&scene, &settings, size, 1)) { *sum += pixel / 60.0; }
        }
        sum
    };
    // Four bounces miss some of the light. Remembered light has kept bouncing.
    assert!(mean(&average(false)) < 0.9 * mean(&reference));
    let remembered = average(true);
    assert_close(mean(&remembered), mean(&reference), 0.03, "the room");
    let tiles = |pixels: &[Vec3]| -> Vec<f32> {
        (0..36).map(|tile| {
            let (left, top) = (tile % 6 * 16, tile / 6 * 16);
            (0..256).map(|i| pixels[((top + i / 16) * size + left + i % 16) as usize].element_mean()).sum::<f32>() / 256.0
        }).collect()
    };
    for (tile, (shown, truth)) in tiles(&remembered).iter().zip(tiles(&reference)).enumerate() {
        assert_close(*shown, truth, 0.12, &format!("tile {tile}"));
    }
}

#[test]
fn remembered_light_is_not_scattered_by_mirrors() {
    let Some(mut harness) = Harness::new() else { return };
    let size = 96;
    harness.tracer.set_upscaling(Some((size, size)));
    for (metallic, roughness) in [(1.0, 0.0), (1.0, 0.5), (1.0, 1.0), (0.5, 0.2), (0.0, 0.1), (0.0, 1.0)] {
        // The side of a box that faces away from the sun, above a floor in it.
        let mut scene = Scene::new(0.1, Vec3::new(0.0, 1.0, 4.0), Vec3::new(0.0, 0.8, 0.0), 40.0);
        let floor = Material { metallic, roughness, ..matte(0.9) };
        scene.add(PrimitiveShape::Plane, Vec3::new(30.0, 0.0, 30.0), Vec3::ZERO, Quat::IDENTITY, floor);
        scene.add(PrimitiveShape::Cube, Vec3::splat(1.6), Vec3::new(0.0, 0.9, 0.0), Quat::IDENTITY, matte(0.7));
        scene.sun(Vec3::new(0.2, -1.0, 0.8), 5.0);
        let mut side = |light_cache| {
            let settings = RaytracingSettings { mode: RaytracingMode::Dlss, light_cache, ..exact(6) };
            for _ in 0..40 { harness.render(&scene, &settings, size, 1); }
            (0..40).map(|_| {
                let image = harness.render(&scene, &settings, size, 1);
                (30..66).flat_map(|y| (30..66).map(move |x| (y * size + x) as usize)).map(|i| image[i].element_mean()).sum::<f32>()
            }).sum::<f32>() / (40.0 * 36.0 * 36.0)
        };
        let (followed, remembered) = (side(false), side(true));
        assert_close(remembered, followed, 0.05, &format!("above metallic {metallic}, roughness {roughness}"));
    }
}

#[test]
fn remembered_light_goes_out_with_its_lamp() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = closed_room();
    let size = 64;
    harness.tracer.set_upscaling(Some((size, size)));
    let settings = RaytracingSettings { mode: RaytracingMode::Dlss, light_cache: true, ..exact(3) };
    let mut lit = Vec::new();
    for _ in 0..40 { lit = harness.render(&scene, &settings, size, 1); }
    let materials = scene.engine.raw_world().query::<Material>().into_iter().map(|(entity, _)| entity).collect::<Vec<_>>();
    for entity in materials { scene.engine.raw_world_mut().get_mut::<Material>(entity).unwrap().emissive = Vec3::ZERO; }
    let mut dark = Vec::new();
    for _ in 0..4 { dark = harness.render(&scene, &settings, size, 1); }
    assert!(mean(&dark) < 0.02 * mean(&lit), "{} of {} left", mean(&dark), mean(&lit));
}

#[test]
fn the_reference_is_unaffected_by_denoising_before_it() {
    let Some(mut harness) = Harness::new() else { return };
    let (scene, _) = noisy_room();
    for _ in 0..4 { harness.render(&scene, &denoised(2), 16, 1); }
    let after = harness.render(&scene, &exact(2), 16, 32);
    let fresh = Harness::new().unwrap().render(&scene, &exact(2), 16, 32);
    assert_eq!(after, fresh);
}

/// A 64x64 picture with one colour in each quarter: top left, top right, bottom
/// left, bottom right.
fn picture(scene: &mut Scene, quarters: [[u8; 4]; 4]) -> TextureHandle {
    let texel = |i: usize| quarters[i / 64 / 32 * 2 + i % 64 / 32];
    scene.engine.get_resource_mut::<RenderAssets>().unwrap().insert_texture(TextureAsset {
        name: "quarters".into(),
        width: 64,
        height: 64,
        rgba8: (0..64 * 64).flat_map(texel).collect(),
        ..TextureAsset::default()
    })
}

#[test]
fn sprites_face_the_camera_with_their_picture_upright() {
    let Some(mut harness) = Harness::new() else { return };
    let fov = 2.0 * (0.5_f32 / 4.0).atan().to_degrees();
    for camera in [Vec3::new(0.0, 0.0, 4.0), Vec3::new(-4.0, 0.0, 0.0), Vec3::new(2.4, 0.0, -3.2)] {
        let mut scene = Scene::new(1.0, camera, Vec3::ZERO, fov);
        // The last quarter is see-through, so the white background shows.
        let quarters = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [0, 0, 0, 0]];
        let texture = Some(picture(&mut scene, quarters));
        scene
            .engine
            .spawn_actor("sprite")
            .with(Transform { rotation: Quat::from_rotation_y(1.0), ..Transform::default() })
            .with(Sprite3D { texture, ..Sprite3D::default() })
            .with(Material { base_color: Vec3::ZERO, emissive: Vec3::ONE, ..Material::default() })
            .build();
        // The sprite fills the view exactly.
        let image = harness.render(&scene, &exact(0), 8, 16);
        for (x, y, expected) in [(0, 0, Vec3::X), (7, 0, Vec3::Y), (0, 7, Vec3::Z), (7, 7, Vec3::ONE)] {
            let seen = image[y * 8 + x];
            assert!(seen.abs_diff_eq(expected, 0.02), "from {camera}: pixel {x},{y} is {seen}, not {expected}");
        }
    }
}

#[test]
fn see_through_parts_of_a_glowing_sprite_give_no_light() {
    let Some(mut harness) = Harness::new() else { return };
    // Light that a floor gets from a sprite hanging over it.
    let mut lit = |alpha_mode: AlphaMode, clear: [u8; 4]| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 1.0, 3.0), Vec3::ZERO, 2.0);
        scene.add(PrimitiveShape::Plane, Vec3::splat(20.0), Vec3::ZERO, Quat::IDENTITY, matte(1.0));
        let green = [0, 255, 0, 255];
        let texture = Some(picture(&mut scene, [clear, green, clear, green]));
        scene
            .engine
            .spawn_actor("sprite")
            .with(Transform { translation: Vec3::Y * 2.0, rotation: Quat::from_rotation_x(PI / 2.0), ..Transform::default() })
            .with(Sprite3D { texture, billboard: false, ..Sprite3D::default() })
            .with(Material { base_color: Vec3::ZERO, emissive: Vec3::splat(3.0), alpha_mode, ..Material::default() })
            .build();
        // One frame: this harness uploads textures anew each time, which restarts the image.
        let image = harness.render(&scene, &exact(1), 32, 64);
        image.iter().sum::<Vec3>() / image.len() as f32
    };
    let whole = lit(AlphaMode::Mask, [255, 0, 0, 255]);
    let half = lit(AlphaMode::Mask, [255, 0, 0, 0]);
    assert_close(half.y, whole.y, 0.03, "light of the solid half");
    assert!(half.x < whole.x * 0.02, "the see-through half still shines: {half}");
    let faint = lit(AlphaMode::Blend, [255, 0, 0, 64]);
    assert_close(faint.x, whole.x * 0.25, 0.05, "light of a quarter opaque half");
}

#[test]
fn soft_sprites_are_left_to_the_rasterizer_in_real_time_modes() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(1.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 5.0);
    let smoke = Material { alpha: 0.5, base_color: Vec3::ZERO, metallic: 1.0, ..Material::default() };
    let sprite = scene.engine.spawn_actor("smoke").with(Transform::default()).with(Sprite3D::default()).with(smoke).build();
    // Traced, half of the white background shows. Left out, all of it does.
    assert_close(mean(&harness.render(&scene, &exact(4), 16, 64)), 0.5, 0.05, "smoke in the reference");
    assert_close(mean(&harness.render(&scene, &raw(4), 16, 1)), 1.0, 0.001, "smoke in real time");
    // Hard edges have no such grain, so those sprites stay traced.
    sprite.get_component_mut::<Material>(&mut scene.engine).unwrap().alpha_mode = AlphaMode::Mask;
    let cutout = mean(&harness.render(&scene, &raw(4), 16, 1));
    assert!(cutout < 0.05, "a cutout sprite lets {cutout} through");

    // Bounced rays still meet it: a mirror shows it.
    let mut scene = Scene::new(1.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 5.0);
    let mirror = Material { base_color: Vec3::ONE, metallic: 1.0, roughness: 0.0, ..Material::default() };
    scene.add(PrimitiveShape::Plane, Vec3::splat(4.0), Vec3::ZERO, Quat::from_rotation_x(PI / 2.0), mirror);
    let empty = mean(&harness.render(&scene, &raw(4), 16, 1));
    let fire = Material { base_color: Vec3::ZERO, emissive: Vec3::splat(5.0), ..Material::default() };
    scene
        .engine
        .spawn_actor("fire")
        .with(Transform { translation: Vec3::Z * 6.0, scale: Vec3::splat(4.0), ..Transform::default() })
        .with(Sprite3D::default())
        .with(fire)
        .build();
    let seen = mean(&harness.render(&scene, &raw(4), 16, 1));
    assert!(seen > empty * 3.0, "the mirror shows {seen}, and {empty} without the fire");
}

fn add_batch(scene: &mut Scene, material: Material, sprites: &[(Vec3, f32, [f32; 4])]) {
    let mut batch = ParticleBatch::default();
    batch.edit().0.extend(sprites.iter().map(|&(position, size, color)| BatchedParticle {
        position,
        size,
        color: color.into(),
        ..BatchedParticle::HIDDEN
    }));
    scene.engine.spawn_actor("batch").with(Transform::default()).with(material).with(batch).build();
}

fn glow(strength: f32) -> Material { Material { base_color: Vec3::ZERO, emissive: Vec3::splat(strength), ..Material::default() } }

#[test]
fn rays_aim_at_every_one_of_many_lamps() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO, 1.0);
    scene.add(PrimitiveShape::Plane, Vec3::splat(20.0), Vec3::ZERO, Quat::IDENTITY, matte(0.5));
    let mut expected = 0.0;
    for i in 0..40 {
        let place = Quat::from_rotation_y(i as f32 * 2.4) * Vec3::new(1.0 + i as f32 * 0.05, 1.0 + (i % 5) as f32 * 0.4, 0.0);
        let radius = 0.05 + (i % 3) as f32 * 0.02;
        let (shape, material) = (Shape { primitive: PrimitiveShape::Sphere, size: Vec3::ONE }, glow(20.0));
        scene.engine
            .spawn_actor("lamp")
            .with(Transform { translation: place, rotation: Quat::from_rotation_x(i as f32), scale: Vec3::splat(radius * 2.0) })
            .bundle(RenderBundle { shape, material, renderable: Renderable { visible: true, ..Renderable::default() } })
            .build();
        expected += 0.5 * 20.0 * radius * radius * place.y / place.length().powi(3);
    }
    let image = harness.render(&scene, &exact(1), 16, 64);
    assert_close(mean(&image), expected, 0.05, "the floor under 40 lamps");
    // Lamps that rays only find by chance leave dots.
    let noise = image.iter().map(|pixel| (pixel.element_mean() / expected - 1.0).abs()).sum::<f32>() / image.len() as f32;
    assert!(noise < 0.3, "pixels are {noise} off");
}

#[test]
fn stretched_lamps_give_as_much_light_as_those_of_that_size() {
    let Some(mut harness) = Harness::new() else { return };
    let mut render = |stretched: bool| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO, 40.0);
        scene.add(PrimitiveShape::Plane, Vec3::splat(20.0), Vec3::ZERO, Quat::IDENTITY, matte(0.5));
        let mut panel = |size: Vec3| {
            let corners = [Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 0.0, -0.5), Vec3::new(0.5, 0.0, 0.5), Vec3::new(-0.5, 0.0, 0.5)];
            let vertices = corners.map(|corner| MeshVertex { position: corner * size, normal: Vec3::NEG_Y, ..MeshVertex::default() });
            let mesh = MeshAsset { name: "panel".into(), vertices: vertices.into(), indices: vec![0, 1, 2, 0, 2, 3], ..MeshAsset::default() };
            scene.engine.get_resource_mut::<RenderAssets>().unwrap().insert_mesh(mesh)
        };
        // The thin ones are alike, but not the same.
        let sizes = [Vec3::new(1.5, 1.0, 0.6), Vec3::new(1.0, 1.0, 0.005), Vec3::new(1.0, 1.0, 0.01)];
        let same = panel(Vec3::ONE);
        let meshes = sizes.map(|size| if stretched { same } else { panel(size) });
        for (i, x) in [-1.0, 0.2, 1.2].into_iter().enumerate() {
            let scale = if stretched { sizes[i] } else { Vec3::ONE };
            let place = Transform { translation: Vec3::new(x, 1.0, 0.0), rotation: Quat::from_rotation_y(1.2 + 0.2 * x), scale };
            let material = glow([1.0, 200.0, 200.0][i]);
            let renderable = Renderable { visible: true, mesh: Some(meshes[i]), ..Renderable::default() };
            scene.engine.spawn_actor("lamp").with(place).bundle(RenderBundle { shape: Shape::default(), material, renderable }).build();
        }
        harness.render(&scene, &exact(1), 24, 256)
    };
    let (stretched, made) = (render(true), render(false));
    let off = stretched.iter().zip(&made).map(|(a, b)| (*a - *b).abs().element_mean()).sum::<f32>() / made.len() as f32 / mean(&made);
    assert!(off < 0.01, "{off}");
}

#[test]
fn every_sprite_of_a_batch_glows_in_its_own_color() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 2.0 * 0.25_f32.atan().to_degrees());
    let (left, right) = (Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0));
    add_batch(&mut scene, glow(1.0), &[(left, 1.0, [1.0, 0.0, 0.0, 1.0]), (right, 1.0, [0.0, 1.0, 0.0, 1.0])]);
    let image = harness.render(&scene, &exact(0), 8, 16);
    assert!(image[3 * 8 + 1].abs_diff_eq(Vec3::X, 0.02), "{}", image[3 * 8 + 1]);
    assert!(image[3 * 8 + 6].abs_diff_eq(Vec3::Y, 0.02), "{}", image[3 * 8 + 6]);
}

#[test]
fn lamps_and_flames_keep_their_light_when_either_changes() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO, 1.0);
    scene.add(PrimitiveShape::Plane, Vec3::splat(20.0), Vec3::ZERO, Quat::IDENTITY, matte(0.5));
    add_batch(&mut scene, glow(20.0), &[(Vec3::new(1.5, 1.0, 0.0), 0.3, [1.0, 0.0, 0.0, 1.0])]);
    let lit = |harness: &mut Harness, scene: &Scene| {
        let image = harness.render(scene, &exact(1), 16, 64);
        image.iter().sum::<Vec3>() / image.len() as f32
    };
    let flame = lit(&mut harness, &scene).x;

    let green = Material { emissive: Vec3::Y * 20.0, ..glow(0.0) };
    scene.add(PrimitiveShape::Sphere, Vec3::splat(0.3), Vec3::new(-1.5, 1.0, 0.0), Quat::IDENTITY, green);
    let with_lamp = lit(&mut harness, &scene);
    assert_close(with_lamp.x, flame, 0.03, "the flame after a lamp came");
    let lamp = with_lamp.y;
    assert!(lamp > 0.01, "{lamp}");

    let batch = scene.engine.raw_world().query::<ParticleBatch>()[0].0;
    let flames = scene.engine.raw_world_mut().get_mut::<ParticleBatch>(batch).unwrap().edit().0;
    flames.push(BatchedParticle { position: Vec3::new(1.5, 1.0, 0.1), ..flames[0] });
    let with_flames = lit(&mut harness, &scene);
    assert_close(with_flames.x, flame * 2.0, 0.05, "two flames");
    assert_close(with_flames.y, lamp, 0.03, "the lamp beside two flames");
}

#[test]
fn particle_light_does_not_depend_on_where_the_camera_is() {
    let Some(mut harness) = Harness::new() else { return };
    // The same spot of floor, seen level and from above. How much a floor
    // reflects depends on the view, so a point light is the measure.
    let place = Vec3::new(1.5, 1.0, 0.0);
    let mut lit = |camera: Vec3, particle: bool| {
        let mut scene = Scene::new(0.0, camera, Vec3::ZERO, 2.0);
        scene.add(PrimitiveShape::Plane, Vec3::splat(20.0), Vec3::ZERO, Quat::IDENTITY, matte(1.0));
        if particle {
            add_batch(&mut scene, glow(20.0), &[(place, 0.3, [1.0, 0.5, 0.0, 1.0])]);
        } else {
            let lamp = PointLight { intensity: 1.0, ..PointLight::default() };
            scene.engine.spawn_actor("lamp").with(Transform { translation: place, ..Transform::default() }).with(lamp).build();
        }
        let image = harness.render(&scene, &exact(1), 16, 64);
        image.iter().sum::<Vec3>() / image.len() as f32
    };
    let [level, above] = [Vec3::new(0.0, 0.4, 5.0), Vec3::new(0.0, 5.0, 0.1)].map(|camera| {
        let (particle, lamp) = (lit(camera, true), lit(camera, false));
        assert!(particle.x > 0.01 && lamp.x > 0.01, "{particle} {lamp}");
        assert_close(particle.y, particle.x * 0.5, 0.02, "tinted by the particle");
        particle.x / lamp.x
    });
    assert_close(level, above, 0.03, "light on the floor");
}

#[test]
fn smoke_casts_a_shadow_and_flames_do_not() {
    let Some(mut harness) = Harness::new() else { return };
    let mut lit = |material: Material| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 1.0, 3.0), Vec3::ZERO, 2.0);
        scene.add(PrimitiveShape::Plane, Vec3::splat(20.0), Vec3::ZERO, Quat::IDENTITY, matte(1.0));
        let direction = Vec3::new(0.0, -1.0, -1.0);
        let sun = DirectionalLight { direction, intensity: 3.0, shadow_mode: ShadowMode::Hard, ..DirectionalLight::default() };
        scene.engine.spawn_actor("sun").with(Transform::default()).with(sun).build();
        add_batch(&mut scene, material, &[(Vec3::new(0.0, 1.5, 1.5), 1.5, [1.0, 1.0, 1.0, 0.75])]);
        mean(&harness.render(&scene, &exact(1), 16, 64))
    };
    let flame = lit(glow(1.0e-3));
    let smoke = lit(Material { base_color: Vec3::ZERO, ..Material::default() });
    assert!(flame > 0.1, "{flame}");
    assert_close(smoke, flame * 0.25, 0.05, "sunlight through smoke that is three quarters opaque");
}

#[test]
fn a_mesh_particle_looks_like_the_mesh_itself() {
    let Some(mut harness) = Harness::new() else { return };
    let turn = Quat::from_rotation_y(0.6);
    let (axis, rotation) = turn.to_axis_angle();
    let mut lit = |particle: bool| {
        let mut scene = Scene::new(0.3, Vec3::new(0.0, 1.0, 3.0), Vec3::ZERO, 40.0);
        scene.add(PrimitiveShape::Plane, Vec3::splat(20.0), Vec3::NEG_Y * 0.5, Quat::IDENTITY, matte(0.6));
        let lamp = PointLight { intensity: 8.0, ..PointLight::default() };
        scene.engine.spawn_actor("lamp").with(Transform { translation: Vec3::new(1.0, 2.0, 1.0), ..Transform::default() }).with(lamp).build();
        if particle {
            let mut batch = ParticleBatch::default();
            batch.form = BatchForm::Meshes;
            let cube = BatchedParticle { size: 0.5, axis, rotation, color: Vec3::splat(0.5).extend(1.0), ..BatchedParticle::HIDDEN };
            batch.edit().0.push(cube);
            let shape = Shape { primitive: PrimitiveShape::Cube, size: Vec3::ONE };
            scene.engine.spawn_actor("batch").with(Transform::default()).with(matte(1.0)).with(shape).with(batch).build();
        } else {
            scene.add(PrimitiveShape::Cube, Vec3::splat(0.5), Vec3::ZERO, turn, matte(0.5));
        }
        harness.render(&scene, &exact(1), 24, 64)
    };
    let (copy, cube) = (lit(true), lit(false));
    assert_close(mean(&copy), mean(&cube), 0.01, "whole image");
    let furthest = copy.iter().zip(&cube).map(|(a, b)| (*a - *b).abs().max_element()).fold(0.0, f32::max);
    assert!(furthest < 0.12, "a pixel differs by {furthest}");
}

#[test]
fn a_trail_glows_along_its_way() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 2.0 * 0.25_f32.atan().to_degrees());
    let mut batch = ParticleBatch::default();
    batch.form = BatchForm::Trails;
    let (particles, trails) = batch.edit();
    particles.push(BatchedParticle { position: Vec3::X, size: 0.6, color: glam::Vec4::ONE, ..BatchedParticle::HIDDEN });
    trails.extend((0..TRAIL_POINTS).map(|index| Vec3::X * (1.0 - 2.0 * index as f32 / (TRAIL_POINTS - 1) as f32)));
    scene.engine.spawn_actor("trail").with(Transform::default()).with(glow(1.0)).with(batch).build();
    let image = harness.render(&scene, &exact(0), 16, 32);
    let column = |x: usize| (0..16).map(|y| image[y * 16 + x].x).sum::<f32>();
    // Wide at its front on the right, and narrow towards its end.
    assert!(column(14) > column(8) * 1.5 && column(8) > column(1) * 1.5 && column(1) > 0.05, "{:?}", [1, 8, 14].map(column));
    assert_eq!(image[16 + 8].x, 0.0);
}

#[test]
fn particles_that_are_not_ray_traced_leave_the_image_alone() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.4, Vec3::new(0.0, 1.0, 3.0), Vec3::ZERO, 40.0);
    scene.add(PrimitiveShape::Plane, Vec3::splat(20.0), Vec3::NEG_Y * 0.5, Quat::IDENTITY, matte(0.6));
    let empty = harness.render(&scene, &exact(2), 16, 16);
    add_batch(&mut scene, glow(5.0), &[(Vec3::ZERO, 1.0, [1.0; 4])]);
    assert!(mean(&harness.render(&scene, &exact(2), 16, 16)) > mean(&empty) * 1.5);
    let batches: Vec<_> = scene.engine.raw_world().query::<ParticleBatch>().into_iter().map(|(entity, _)| entity).collect();
    for entity in batches { scene.engine.raw_world_mut().get_mut::<ParticleBatch>(entity).unwrap().ray_traced = false; }
    assert_eq!(harness.render(&scene, &exact(2), 16, 16), empty);
}

/// A card that glows in the colors of the coordinates printed on it.
fn add_card(scene: &mut Scene, position: Vec3, rotation: Quat, size: f32) {
    let assets = scene.engine.get_resource_mut::<RenderAssets>().unwrap();
    let texture = assets.insert_texture(TextureAsset {
        name: "coordinates".into(),
        width: 256,
        height: 256,
        rgba8: (0..256 * 256).flat_map(|i: u32| [(i % 256) as u8, (i / 256) as u8, 255, 255]).collect(),
        ..TextureAsset::default()
    });
    let vertices = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        .map(|(x, y)| MeshVertex { position: Vec3::new(x, y, 0.0) * size, normal: Vec3::Z, uv: glam::Vec2::new(x + 0.5, y + 0.5), ..MeshVertex::default() });
    let mesh = assets.insert_mesh(MeshAsset { name: "card".into(), vertices: vertices.to_vec(), indices: vec![0, 1, 2, 0, 2, 3], ..MeshAsset::default() });
    scene.engine
        .spawn_actor("card")
        .with(Transform { translation: position, rotation, ..Transform::default() })
        .bundle(RenderBundle {
            shape: Shape::default(),
            material: Material { base_color: Vec3::ZERO, emissive: Vec3::ONE, emissive_texture: Some(texture), double_sided: true, ..Material::default() },
            renderable: Renderable { visible: true, mesh: Some(mesh), ..Renderable::default() },
        })
        .build();
}

/// Which coordinates each pixel shows, where it shows the card and nothing else.
fn coordinates(image: &[Vec3]) -> Vec<Option<glam::Vec2>> {
    let encoded = |v: f32| if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    let full = image.iter().map(|pixel| pixel.z).fold(0.0, f32::max) * 0.8;
    image.iter().map(|pixel| (pixel.z > full).then(|| glam::Vec2::new(encoded(pixel.x / pixel.z), encoded(pixel.y / pixel.z)))).collect()
}

/// How many pixels the motion is off on average. `scene` takes the time and how rough what
/// is shiny is. With a roughness, this is about the motion of reflections.
fn motion_error(scene: &dyn Fn(f32, f32) -> Scene, roughness: Option<f32>) -> f32 {
    let mut harness = Harness::new().unwrap();
    let size = 160;
    let guided = RaytracingSettings { mode: RaytracingMode::Dlss, ..exact(6) };
    harness.tracer.set_upscaling(Some((size, size)));
    let [before, after] = [0.0, 1.0].map(|time| {
        harness.render(&scene(time, roughness.unwrap_or(0.0)), &guided, size, 1);
        let texels = harness.gbuffer(size);
        (texels, coordinates(&Harness::new().unwrap().render(&scene(time, 0.0), &exact(6), size, 64)))
    });
    let mut errors = Vec::new();
    for (i, texel) in after.0.iter().enumerate() {
        let motion = match roughness {
            Some(_) => [texel.specular_motion, texel.specular_motion >> 16].map(|bits| half::f16::from_bits(bits as u16).to_f32()),
            None => texel.motion,
        };
        let (x, y) = ((i as u32 % size) as f32 + motion[0], (i as u32 / size) as f32 + motion[1]);
        let at = |x: f32, y: f32| {
            let inside = (0.0..size as f32).contains(&x) && (0.0..size as f32).contains(&y);
            inside.then(|| before.1[(y as u32 * size + x as u32) as usize]).flatten()
        };
        let (Some(now), Some(a), Some(b), Some(c), Some(d)) =
            (after.1[i], at(x, y), at(x + 1.0, y), at(x, y + 1.0), at(x + 1.0, y + 1.0)) else { continue };
        let found = a.lerp(b, x.fract()).lerp(c.lerp(d, x.fract()), y.fract());
        // From coordinates to pixels.
        let (Some(left), Some(right), Some(up), Some(down)) = (at(x - 3.0, y), at(x + 3.0, y), at(x, y - 3.0), at(x, y + 3.0)) else { continue };
        let pixels = (glam::Mat2::from_cols(right - left, down - up) * (1.0 / 6.0)).inverse();
        // Where glass folds the image, the coordinates hardly tell pixels apart, and noise
        // would count as hundreds of them.
        errors.push((pixels * (found - now)).length().min(10.0));
    }
    assert!(errors.len() > 100, "the card shows on {} pixels", errors.len());
    errors.iter().sum::<f32>() / errors.len() as f32
}

#[test]
fn reflections_and_glass_are_followed_as_everything_moves() {
    if Harness::new().is_none() { return };
    let metal = |roughness| Material { base_color: Vec3::ONE, metallic: 1.0, roughness, ..Material::default() };
    let (slab, block, ball) = (Vec3::new(4.0, 4.0, 0.1), Vec3::new(4.0, 4.0, 1.0), Vec3::splat(2.0));
    let (behind, far_behind) = ((Vec3::new(-0.2, 0.0, 5.0), 3.0), (Vec3::new(0.0, 0.0, 5.0), 16.0));
    let (beyond, near_beyond) = ((Vec3::new(0.0, -0.3, -4.0), 2.4), (Vec3::new(0.0, 0.0, -4.0), 3.0));
    // What is shiny or clear, whether it is metal, and where the card is that shows in it.
    for (name, shape, size, z, is_metal, (card, card_size)) in [
        ("mirror", PrimitiveShape::Cube, slab, -2.0, true, behind),
        ("chrome ball", PrimitiveShape::Sphere, ball, -2.0, true, far_behind),
        ("window", PrimitiveShape::Cube, slab, -1.0, false, beyond),
        ("glass block", PrimitiveShape::Cube, block, -1.0, false, beyond),
        ("glass ball", PrimitiveShape::Sphere, ball, -1.0, false, near_beyond),
    ] {
        let scene = |time: f32, roughness: f32| {
            let place = Vec3::new(0.0, 0.0, z) + Vec3::new(0.02, 0.01, 0.03) * time;
            let camera = Vec3::new(0.06, 0.02, -0.08) * time;
            let mut scene = Scene::new(0.0, Vec3::new(0.3, 0.8, 4.0) + camera, Vec3::new(0.0, 0.0, z) + camera, 40.0);
            let material = if is_metal { metal(roughness) } else { solid_glass(Vec3::ONE) };
            let turn = Quat::from_axis_angle(Vec3::new(0.3, 1.0, 0.1).normalize(), 0.01 * time);
            scene.add(shape, size, place, turn, material);
            add_card(&mut scene, card + Vec3::new(0.05, 0.02, 0.04) * time, Quat::from_rotation_y(0.1), card_size);
            scene
        };
        for roughness in [None, is_metal.then_some(0.2)].into_iter().take(1 + usize::from(is_metal)) {
            let error = motion_error(&scene, roughness);
            assert!(error < 0.3, "{name}, roughness {roughness:?}: {error} pixels off");
        }
    }
}

#[test]
fn dlss_follows_what_polished_metal_reflects() {
    let Some(mut harness) = Harness::new() else { return };
    let size = 32;
    // A still slab, and in it a wall behind the camera that slides to the right.
    let mut centre = |mode, roughness, metallic| {
        harness.tracer.set_upscaling((mode == RaytracingMode::Dlss).then_some((size, size)));
        for x in [0.0, 0.1] {
            let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 3.0), Vec3::ZERO, 40.0);
            let slab = Material { base_color: Vec3::new(1.0, 0.8, 0.3), metallic, roughness, ..Material::default() };
            scene.add(PrimitiveShape::Cube, Vec3::new(4.0, 4.0, 1.0), Vec3::new(0.0, 0.0, -0.5), Quat::IDENTITY, slab);
            scene.add(PrimitiveShape::Cube, Vec3::new(30.0, 30.0, 1.0), Vec3::new(x, 0.0, 5.5), Quat::IDENTITY, matte(0.8));
            harness.render(&scene, &RaytracingSettings { mode, ..exact(2) }, size, 1);
        }
        harness.gbuffer(size)[(size / 2 * size + size / 2) as usize]
    };
    // 3 to the slab, and 5 from there to the wall.
    let polished = centre(RaytracingMode::Dlss, 0.15, 1.0);
    assert_close(polished.depth, 8.0, 0.01, "depth of the reflection");
    assert_close(polished.previous_depth, 8.0, 0.01, "previous depth of the reflection");
    assert_motion(&polished, [-pixels(0.1, 8.0, size, 40.0), 0.0], "reflection");
    for (what, mode, roughness, metallic) in [
        ("rougher metal", RaytracingMode::Dlss, 0.25, 1.0),
        ("polished plastic", RaytracingMode::Dlss, 0.15, 0.0),
        ("metal for the denoiser", RaytracingMode::Denoised, 0.15, 1.0),
    ] {
        let surface = centre(mode, roughness, metallic);
        assert_close(surface.depth, 3.0, 0.01, what);
        assert_motion(&surface, [0.0, 0.0], what);
    }
}

/// One of the textures for DLSS, from a frame traced at `size`.
fn dlss_input(harness: &mut Harness, scene: &Scene, view: DlssView, size: u32) -> Vec<f32> {
    let settings = RaytracingSettings { mode: RaytracingMode::Dlss, dlss_view: view, ..exact(2) };
    harness.tracer.set_upscaling(Some((size, size)));
    harness.render(scene, &settings, size, 1);
    let texture = |format, usage| {
        harness.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
            view_formats: &[],
        })
    };
    let color_format = wgpu::TextureFormat::Rgba32Float;
    let color = texture(color_format, wgpu::TextureUsages::COPY_SRC);
    let depth = texture(SCENE_DEPTH_FORMAT, wgpu::TextureUsages::empty());
    let target = TraceTarget {
        color: color.create_view(&Default::default()),
        color_format,
        depth: depth.create_view(&Default::default()),
        area: [0, 0, size, size],
    };
    let buffer = harness.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: size as u64 * size as u64 * 16,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut encoder = harness.device.create_command_encoder(&Default::default());
    // Else the values would be changed to show as they are after tone mapping.
    let mut frame = build_render_frame(&scene.engine);
    frame.post_processing.tone_mapper = ToneMapper::Off;
    harness.tracer.resolve(&mut encoder, &frame, &target);
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size * 16), rows_per_image: None };
    encoder.copy_texture_to_buffer(color.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, color.size());
    harness.queue.submit([encoder.finish()]);
    harness.read::<[f32; 4]>(&buffer, size).iter().map(|pixel| pixel[0]).collect()
}

#[test]
fn dlss_is_told_where_a_shadow_has_just_been() {
    let Some(mut harness) = Harness::new() else { return };
    // Seen from above, a slab slides along X. Its shadow falls ahead of it.
    let size = 128;
    let mut frame = |position: f32, slant: f32| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 10.0, 0.0), Vec3::ZERO, 50.0);
        scene.add(PrimitiveShape::Plane, Vec3::new(20.0, 0.0, 20.0), Vec3::ZERO, Quat::IDENTITY, matte(0.8));
        scene.add(PrimitiveShape::Cube, Vec3::new(2.0, 0.2, 2.0), Vec3::new(position, 3.0, 0.0), Quat::IDENTITY, matte(0.8));
        scene.sun(Vec3::new(slant, -1.0, 0.0), 3.0);
        dlss_input(&mut harness, &scene, DlssView::Responsivity, size)
    };
    let mut position = -4.0;
    let mut moving = Vec::new();
    for _ in 0..30 {
        position += 0.1;
        moving = frame(position, 1.0);
    }
    // At the floor's point (x, 0). X points to the left in the picture.
    let at = |image: &[f32], x: f32| image[(size / 2 * size) as usize + (size as f32 / 2.0 - pixels(x, 10.0, size, 50.0)) as usize];
    // With the light, the shadow is 3 further along.
    let (left, right) = (position + 3.0 - 1.0, position + 3.0 + 1.0);
    assert!(at(&moving, left - 0.2) > 0.9, "where it has just been: {}", at(&moving, left - 0.2));
    assert!(at(&moving, right - 0.2) > 0.9, "where it has just come: {}", at(&moving, right - 0.2));
    assert_eq!((at(&moving, left + 0.5), at(&moving, right + 0.5)), (0.0, 0.0), "well inside, and where it has never been");
    for _ in 0..30 { frame(position, 1.0); }
    assert!(frame(position, 1.0).iter().all(|value| *value == 0.0), "nothing moves any more");
    // The light moves the shadow back.
    for step in 1..=20 { moving = frame(position, 1.0 - 0.02 * step as f32); }
    let turned = right - 3.0 * 0.4;
    assert!(at(&moving, turned + 0.2) > 0.9, "where it was before the light turned: {}", at(&moving, turned + 0.2));
}

#[test]
fn shadows_that_stand_still_are_left_to_dlss_as_the_camera_moves() {
    let Some(mut harness) = Harness::new() else { return };
    let size = 128;
    // A lamp flickers, which is no reason either.
    let mut frame = |time: f32| {
        let mut scene = Scene::new(0.0, Vec3::new(time * 0.05, 3.0, 6.0 - time * 0.03), Vec3::new(time * 0.02, 0.0, 0.0), 50.0);
        scene.add(PrimitiveShape::Plane, Vec3::new(20.0, 0.0, 20.0), Vec3::ZERO, Quat::IDENTITY, matte(0.8));
        scene.add(PrimitiveShape::Cube, Vec3::new(1.0, 2.0, 1.0), Vec3::Y, Quat::from_rotation_y(0.4), matte(0.8));
        scene.sun(Vec3::new(1.0, -1.0, -0.4), 3.0);
        let light = PointLight { intensity: 1.0 + 0.5 * time.sin(), shadow_mode: ShadowMode::Soft, ..PointLight::default() };
        scene.engine.spawn_actor("lamp").with(Transform { translation: Vec3::new(-3.0, 2.0, 1.0), ..Transform::default() }).with(light).build();
        dlss_input(&mut harness, &scene, DlssView::Responsivity, size)
    };
    for step in 0..40 {
        let marked = frame(step as f32).iter().filter(|value| **value > 0.0).count();
        assert_eq!(marked, 0, "pixels marked in frame {step}");
    }
}

fn metal(roughness: f32) -> Material { Material { base_color: Vec3::ONE, metallic: 1.0, roughness, ..Material::default() } }

#[test]
fn photons_do_not_repeat_the_light_that_paths_find() {
    let Some(mut harness) = Harness::new() else { return };
    // Sunlight that a metal wall sends down to the floor in front of it.
    let mut render = |caustics: bool| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 4.0, 0.01), Vec3::ZERO, 12.0);
        scene.add(PrimitiveShape::Plane, Vec3::new(20.0, 0.0, 20.0), Vec3::ZERO, Quat::IDENTITY, matte(0.5));
        scene.add(PrimitiveShape::Cube, Vec3::new(0.2, 4.0, 6.0), Vec3::new(1.6, 2.0, 0.0), Quat::IDENTITY, metal(0.19));
        scene.sun(Vec3::new(1.0, -0.8, 0.0), 3.0);
        mean(&harness.render(&scene, &RaytracingSettings { caustics, ..exact(3) }, 24, 2048))
    };
    assert_close(render(true), render(false), 0.03, "light off a metal wall");
}

#[test]
fn a_lamp_behind_glass_shows_in_a_mirror() {
    let Some(mut harness) = Harness::new() else { return };
    for (name, pane) in [("window", Material { thin_glass: true, ..solid_glass(Vec3::ONE) }), ("slab", solid_glass(Vec3::ONE))] {
        for (roughness, caustics) in [(0.0, false), (0.15, false), (0.0, true), (0.15, true)] {
            // The camera is between the mirror and the pane, with its back to the lamp.
            let mut scene = Scene::new(0.0, Vec3::ZERO, Vec3::NEG_Z, 6.0);
            scene.add(PrimitiveShape::Cube, Vec3::new(4.0, 4.0, 0.1), Vec3::new(0.0, 0.0, -3.0), Quat::IDENTITY, metal(roughness));
            scene.add(PrimitiveShape::Cube, Vec3::new(6.0, 6.0, 0.05), Vec3::new(0.0, 0.0, 2.0), Quat::IDENTITY, pane.clone());
            scene.add(PrimitiveShape::Cube, Vec3::new(3.0, 3.0, 0.1), Vec3::new(0.0, 0.0, 5.0), Quat::IDENTITY, glow(2.0));
            let seen = center(&harness.render(&scene, &RaytracingSettings { caustics, ..exact(6) }, 9, 256), 9);
            // The pane takes up to 15%, and the mirror gives some of that back.
            assert!((1.65..1.95).contains(&seen), "{name}, roughness {roughness}, caustics {caustics}: {seen}");
        }
    }
}

#[test]
fn windows_dim_neither_lamps_nor_fog() {
    let Some(mut harness) = Harness::new() else { return };
    let settings = RaytracingSettings { firefly_clamp: 10.0, ..exact(6) };
    let mut render = |window: bool, bright: f32, fog: f32| {
        let mut scene = Scene::new(0.0, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 6.0);
        if window { scene.add(PrimitiveShape::Cube, Vec3::new(4.0, 4.0, 0.02), Vec3::new(0.0, 0.0, 3.0), Quat::IDENTITY, Material { thin_glass: true, ..solid_glass(Vec3::ONE) }); }
        scene.add(PrimitiveShape::Cube, Vec3::new(3.0, 3.0, 0.1), Vec3::ZERO, Quat::IDENTITY, glow(bright));
        let mut frame = build_render_frame(&scene.engine);
        frame.fog = Some(VolumetricFog { enabled: fog > 0.0, density: fog, ..VolumetricFog::default() });
        center(&harness.render_frame(&scene, &frame, &settings, 9, 512), 9)
    };
    // Brighter than what bounced light is limited to.
    assert_close(render(true, 50.0, 0.0) / 50.0, render(true, 1.0, 0.0), 0.02, "a bright lamp behind a window");
    // The window reflects some of the dark behind the camera instead.
    assert_close(render(true, 0.0, 0.1), render(false, 0.0, 0.1), 0.15, "fog in front of something black behind a window");
}

#[test]
fn only_light_that_reaches_fog_makes_it_bright() {
    let Some(mut harness) = Harness::new() else { return };
    let mut render = |roof: bool, sky: f32, bounces: u32| {
        let mut scene = Scene::new(sky, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 6.0);
        scene.sun(Vec3::NEG_Y, 4.0);
        if roof { scene.add(PrimitiveShape::Cube, Vec3::new(400.0, 0.1, 400.0), Vec3::new(0.0, 5.0, 0.0), Quat::IDENTITY, glow(0.0)); }
        let mut frame = build_render_frame(&scene.engine);
        frame.fog = Some(VolumetricFog { enabled: true, density: 0.2, color: Vec3::ONE, anisotropy: 0.0 });
        center(&harness.render_frame(&scene, &frame, &exact(bounces), 9, 256), 9)
    };
    // Thick enough that nothing behind it shows. Then it is as bright as the light it turns.
    assert_close(render(false, 0.0, 4), 4.0 * 0.18, 0.03, "fog in the sun");
    let dark = render(true, 0.0, 4);
    assert!(dark < 0.01, "fog under a roof: {dark}");
    assert_close(render(false, 0.5, 4), 4.0 * 0.18 + 0.5, 0.05, "fog in the sun, under a sky");
    assert_close(render(false, 0.5, 0), 4.0 * 0.18 + 0.5, 0.05, "the same without bounces");
}

#[test]
fn fog_in_a_glowing_room_gets_all_of_its_light() {
    let Some(mut harness) = Harness::new() else { return };
    let mut scene = Scene::new(0.0, Vec3::ZERO, Vec3::NEG_Z, 6.0);
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for side in [-10.0, 10.0] {
            let wall = Material { base_color: Vec3::splat(0.5), emissive: Vec3::ONE, roughness: 1.0, ..Material::default() };
            scene.add(PrimitiveShape::Cube, Vec3::splat(20.0) - axis * 19.0, axis * side, Quat::IDENTITY, wall);
        }
    }
    let mut frame = build_render_frame(&scene.engine);
    frame.fog = Some(VolumetricFog { enabled: true, density: 2.0, color: Vec3::ONE, anisotropy: 0.0 });
    let seen = center(&harness.render_frame(&scene, &frame, &exact(6), 9, 1024), 9);
    // What the walls send, and what they pass on of that four times.
    let expected = 4.0 * std::f32::consts::PI * 0.18 + 0.5 + 0.25 + 0.125 + 0.0625;
    assert_close(seen, expected, 0.1, "fog in a glowing room");
    // The walls remember what they pass on, so that it goes on for ever.
    harness.tracer.set_upscaling(Some((9, 9)));
    let settings = RaytracingSettings { mode: RaytracingMode::Dlss, light_cache: true, ..exact(6) };
    let seen = (0..120).map(|_| center(&harness.render_frame(&scene, &frame, &settings, 9, 1), 9)).skip(80).sum::<f32>() / 40.0;
    assert_close(seen, expected + 0.0625, 0.1, "the same with a light cache");
}

#[test]
fn fog_goes_dark_with_its_lamp() {
    let Some(mut harness) = Harness::new() else { return };
    harness.tracer.set_upscaling(Some((32, 32)));
    let settings = RaytracingSettings { mode: RaytracingMode::Dlss, light_cache: true, ..exact(3) };
    let mut scene = closed_room();
    let mut render = |scene: &Scene, frames: usize| {
        let mut frame = build_render_frame(&scene.engine);
        frame.fog = Some(VolumetricFog { enabled: true, density: 1.0, color: Vec3::ONE, anisotropy: 0.0 });
        (0..frames).map(|_| mean(&harness.render_frame(scene, &frame, &settings, 32, 1))).last().unwrap()
    };
    let lit = render(&scene, 60);
    let materials = scene.engine.raw_world().query::<Material>().into_iter().map(|(entity, _)| entity).collect::<Vec<_>>();
    for entity in materials { scene.engine.raw_world_mut().get_mut::<Material>(entity).unwrap().emissive = Vec3::ZERO; }
    let dark = render(&scene, 4);
    assert!(dark < 0.02 * lit, "{dark} of {lit} left");
}

#[test]
fn fog_that_was_hidden_has_its_light_when_it_comes_into_view() {
    let Some(mut harness) = Harness::new() else { return };
    harness.tracer.set_upscaling(Some((9, 9)));
    let settings = RaytracingSettings { mode: RaytracingMode::Dlss, ..exact(2) };
    let mut render = |covered: bool, frames: usize| {
        let mut scene = Scene::new(0.5, Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 6.0);
        scene.sun(Vec3::NEG_Y, 4.0);
        if covered { scene.add(PrimitiveShape::Cube, Vec3::new(1.0, 1.0, 0.01), Vec3::new(0.0, 0.0, 3.0), Quat::IDENTITY, glow(0.0)); }
        let mut frame = build_render_frame(&scene.engine);
        frame.fog = Some(VolumetricFog { enabled: true, density: 0.2, color: Vec3::ONE, anisotropy: 0.0 });
        (0..frames).map(|_| center(&harness.render_frame(&scene, &frame, &settings, 9, 1), 9)).last().unwrap()
    };
    render(true, 60);
    let first = render(false, 1);
    assert_close(first, render(false, 60), 0.1, "right after what hid it is gone");
}

#[test]
fn fog_in_the_sun_does_not_shine_through_walls() {
    let Some(mut harness) = Harness::new() else { return };
    let settings = RaytracingSettings { mode: RaytracingMode::Raw, ..exact(1) };
    // In a closed room with thin walls, for some frames.
    let mut seen = |turn_per_frame: f32| {
        let mut image = Vec::new();
        for turn in (0..24).map(|i| 0.4 + i as f32 * turn_per_frame) {
            let camera = Vec3::new(-2.0, 0.0, 3.0);
            let mut scene = Scene::new(0.0, camera, camera + Vec3::new(turn.sin(), 0.1, -turn.cos()), 60.0);
            scene.sun(Vec3::new(0.4, -1.0, 0.2), 10.0);
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                for side in [-5.0, 5.0] {
                    scene.add(PrimitiveShape::Cube, Vec3::splat(10.1) - axis * 10.0, axis * side, Quat::IDENTITY, matte(0.5));
                }
            }
            let mut frame = build_render_frame(&scene.engine);
            frame.fog = Some(VolumetricFog { enabled: true, density: 0.08, color: Vec3::ONE, anisotropy: 0.0 });
            image = harness.render_frame(&scene, &frame, &settings, 24, 1);
        }
        mean(&image)
    };
    let (still, turning) = (seen(0.0001), seen(0.03));
    assert!(still < 0.001 && turning < 0.001, "{still}, and {turning} while turning");
}

#[test]
fn objects_turned_inside_out_by_their_scale_look_the_same() {
    let Some(mut harness) = Harness::new() else { return };
    for (name, material) in [("matte", matte(0.7)), ("glass", solid_glass(Vec3::new(0.9, 0.5, 0.3))), ("metal", metal(0.1)), ("lamp", glow(2.0))] {
        for double_sided in [true, false] {
            let mut render = |scale: Vec3| {
                let mut scene = Scene::new(0.3, Vec3::new(0.0, 1.0, 4.0), Vec3::ZERO, 40.0);
                scene.add(PrimitiveShape::Plane, Vec3::new(20.0, 0.0, 20.0), Vec3::new(0.0, -1.0, 0.0), Quat::IDENTITY, matte(0.4));
                let renderable = Renderable { visible: true, ..Renderable::default() };
                let shape = Shape { primitive: PrimitiveShape::Sphere, size: Vec3::splat(1.6) };
                let material = Material { double_sided, ..material.clone() };
                scene.engine.spawn_actor("ball").with(Transform { scale, ..Transform::default() }).bundle(RenderBundle { shape, material, renderable }).build();
                scene.sun(Vec3::new(0.0, -1.0, -0.5), 3.0);
                harness.render(&scene, &exact(4), 48, 64)
            };
            let (plain, flipped) = (render(Vec3::ONE), render(Vec3::new(-1.0, 1.0, 1.0)));
            let off = plain.iter().zip(&flipped).map(|(a, b)| (*a - *b).abs().element_mean()).sum::<f32>() / plain.len() as f32;
            assert!(off < 0.02, "{name}, double sided {double_sided}: {off}");
        }
    }
}

struct Dice(u32);
impl Dice {
    fn roll(&mut self) -> f32 { self.0 = self.0.wrapping_mul(747796405).wrapping_add(2891336453); let w = ((self.0 >> ((self.0 >> 28) + 4)) ^ self.0).wrapping_mul(277803737); (((w >> 22) ^ w) >> 8) as f32 / 16777216.0 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.roll() }
    fn vec(&mut self, a: f32, b: f32) -> Vec3 { Vec3::new(self.range(a, b), self.range(a, b), self.range(a, b)) }
}

fn random_scene(seed: u32) -> (Scene, String) {
    let mut dice = Dice(seed.wrapping_mul(7919) + 17);
    let mut told = String::new();
    let mut scene = Scene::new(dice.range(0.0, 0.6), Vec3::new(dice.range(-2.0, 2.0), dice.range(1.0, 3.0), 6.0), Vec3::new(0.0, 0.8, 0.0), 45.0);
    let floor = Material { base_color: dice.vec(0.2, 0.9), roughness: dice.range(0.2, 1.0), ..Material::default() };
    scene.add(PrimitiveShape::Plane, Vec3::new(20.0, 0.0, 20.0), Vec3::ZERO, Quat::IDENTITY, floor);
    for _ in 0..7 {
        let color = dice.vec(0.2, 0.95);
        let roughness = dice.range(0.05, 1.0);
        let kind = (dice.roll() * 8.0) as u32;
        let base = Material { base_color: color, roughness, double_sided: dice.roll() < 0.5, ..Material::default() };
        let material = match kind {
            0 | 1 => base,
            2 => Material { metallic: 1.0, roughness: dice.range(0.0, 0.5), ..base },
            3 => Material { metallic: dice.roll(), ..base },
            4 => Material { is_glass: true, roughness: if dice.roll() < 0.5 { 0.0 } else { 0.3 }, ior: 1.5, ..base },
            5 => Material { is_glass: true, thin_glass: true, roughness: 0.0, ..base },
            6 => Material { alpha: dice.range(0.1, 0.9), alpha_mode: AlphaMode::Blend, ..base },
            _ => Material { emissive: dice.vec(0.0, 4.0), ..base },
        };
        told += &format!("{} ", ["matte", "matte", "metal", "mixed", "glass", "thin", "blend", "glow"][kind as usize]);
        let shape = if dice.roll() < 0.5 { PrimitiveShape::Sphere } else { PrimitiveShape::Cube };
        let place = Vec3::new(dice.range(-2.5, 2.5), dice.range(0.3, 2.0), dice.range(-2.5, 2.0));
        let flip = if dice.roll() < 0.3 { Vec3::new(-1.0, 1.0, 1.0) } else { Vec3::ONE };
        let axis = dice.vec(-1.0, 1.0).normalize_or_zero() + Vec3::Y * 0.01;
        let size = dice.vec(0.4, 1.3);
        scene.engine.spawn_actor("thing").with(Transform { translation: place, rotation: Quat::from_axis_angle(axis.normalize(), dice.range(0.0, 6.0)), scale: flip })
            .bundle(RenderBundle { shape: Shape { primitive: shape, size: if matches!(shape, PrimitiveShape::Sphere) { Vec3::splat(size.x) } else { size } }, material, renderable: Renderable { visible: true, ..Renderable::default() } }).build();
    }
    if dice.roll() < 0.6 { scene.sun(Vec3::new(dice.range(-1.0, 1.0), -1.0, dice.range(-1.0, 1.0)), dice.range(0.5, 4.0)); told += "sun "; }
    if dice.roll() < 0.6 {
        let light = PointLight { intensity: dice.range(2.0, 15.0), shadow_mode: ShadowMode::Soft, ..PointLight::default() };
        scene.engine.spawn_actor("lamp").with(Transform { translation: Vec3::new(dice.range(-3.0, 3.0), 4.0, dice.range(-2.0, 3.0)), ..Transform::default() }).with(light).build(); told += "point ";
    }
    (scene, told)
}

#[test]
fn every_way_to_trace_a_scene_gives_the_same_light() {
    if Harness::new().is_none() { return };
    let size = 32;
    let reference = RaytracingSettings { firefly_clamp: 0.0, ..RaytracingSettings::default() };
    for seed in [3, 15] {
        let (scene, inside) = random_scene(seed);
        let expected = mean(&Harness::new().unwrap().render(&scene, &reference, size, 1024));
        let photons = RaytracingSettings { caustics: true, ..reference.clone() };
        assert_close(mean(&Harness::new().unwrap().render(&scene, &photons, size, 1024)), expected, 0.02, &format!("photons, {inside}"));
        for (light_cache, caustics) in [(false, false), (true, true)] {
            let mut harness = Harness::new().unwrap();
            harness.tracer.set_upscaling(Some((size, size)));
            let settings = RaytracingSettings { mode: RaytracingMode::Dlss, light_cache, caustics, ..reference.clone() };
            // The light cache has to learn first.
            for _ in 0..30 { harness.render(&scene, &settings, size, 16); }
            let found = (0..40).map(|_| mean(&harness.render(&scene, &settings, size, 16))).sum::<f32>() / 40.0;
            assert_close(found, expected, 0.03, &format!("light cache {light_cache}, photons {caustics}, {inside}"));
        }
    }
}

#[test]
fn anything_can_change_at_any_time() {
    let Some(mut harness) = Harness::new() else { return };
    let mut dice = Dice(5);
    let modes = [RaytracingMode::Reference, RaytracingMode::Raw, RaytracingMode::Denoised, RaytracingMode::Dlss];
    let mut settings = RaytracingSettings::default();
    let (mut size, mut seed) = (32, 0);
    for step in 0..150 {
        if dice.roll() < 0.25 { seed = (dice.roll() * 60.0) as u32; }
        if dice.roll() < 0.15 { size = [1, 2, 7, 8, 9, 31, 32, 48, 65][(dice.roll() * 9.0) as usize]; }
        if dice.roll() < 0.2 { settings.mode = modes[(dice.roll() * 4.0) as usize]; }
        if dice.roll() < 0.2 { settings.caustics = !settings.caustics; }
        if dice.roll() < 0.2 { settings.light_cache = !settings.light_cache; }
        if dice.roll() < 0.1 { settings.max_bounces = [0, 1, 2, 6, 40][(dice.roll() * 5.0) as usize]; }
        if dice.roll() < 0.1 { settings.photons = [0, 1, 5000, u32::MAX][(dice.roll() * 4.0) as usize]; }
        if dice.roll() < 0.1 { harness.tracer.reset_history(); }
        if dice.roll() < 0.1 { let half = (size / 2).max(1); harness.tracer.set_upscaling((dice.roll() < 0.7).then_some((size, size)).or((dice.roll() < 0.3).then_some((half, half)))); }
        let (mut scene, _) = match seed % 10 {
            0 => (Scene::new(0.3, Vec3::Y, Vec3::ZERO, 60.0), String::new()),
            1 => {
                // Far more lights than are looked at one by one.
                let (mut scene, told) = random_scene(seed);
                for i in 0..50 {
                    let light = PointLight { intensity: dice.range(0.0, 3.0), shadow_mode: ShadowMode::Soft, ..PointLight::default() };
                    scene.engine.spawn_actor("lamp").with(Transform { translation: Vec3::new((i % 7) as f32 - 3.0, 2.0, (i / 7) as f32 - 3.0), ..Transform::default() }).with(light).build();
                }
                (scene, told)
            }
            2 => {
                let (mut scene, told) = random_scene(seed);
                for scale in [Vec3::ZERO, Vec3::splat(f32::NAN), Vec3::new(1.0, 0.0, 1.0), Vec3::splat(1.0e6), Vec3::splat(1.0e-7), Vec3::NEG_ONE] {
                    scene.engine.spawn_actor("odd").with(Transform { scale, translation: dice.vec(-2.0, 2.0), ..Transform::default() }).bundle(RenderBundle {
                        shape: Shape::default(), material: Material { emissive: Vec3::ONE, ..Material::default() }, renderable: Renderable { visible: true, ..Renderable::default() },
                    }).build();
                }
                (scene, told)
            }
            _ => random_scene(seed),
        };
        let wobble = dice.vec(-0.05, 0.05);
        let camera = scene.engine.get_resource_mut::<Camera>().unwrap();
        camera.position += wobble;
        // Inside things too.
        if dice.roll() < 0.05 { camera.position = dice.vec(-1.0, 1.0); }
        let image = harness.render(&scene, &settings, size, 1);
        let bad = image.iter().filter(|p| !p.is_finite() || p.min_element() < 0.0).count();
        assert_eq!(bad, 0, "step {step}, seed {seed}, size {size}, {settings:?}");
        let odd = harness.gbuffer(harness.tracer.stats().size.0).iter().filter(|t| !t.depth.is_finite() || !t.motion[0].is_finite() || !t.motion[1].is_finite() || !t.previous_depth.is_finite() || !t.moving_shadow.is_finite()).count();
        assert_eq!(odd, 0, "guides, step {step}, seed {seed}, size {size}, {settings:?}");
    }
}

#[test]
fn a_lens_blurs_by_the_distance_from_its_focus() {
    let Some(mut harness) = Harness::new() else { return };
    const SIZE: u32 = 64;
    const FOV: f32 = 12.0;
    let edge = (FOV / 2.0).to_radians().tan();
    // The brightness of a small lamp's picture, and its variance around the middle.
    let mut picture = |distance: f32, in_mirror: bool, depth_of_field: DepthOfField| {
        let mut scene = Scene::new(0.0, Vec3::ZERO, Vec3::NEG_Z, FOV);
        scene.engine.insert_resource(PostProcessing { depth_of_field, ..PostProcessing::default() });
        let lamp = Material { emissive: Vec3::ONE, ..matte(0.0) };
        let place = if in_mirror { Vec3::new(distance - 2.0, 0.0, -2.0) } else { Vec3::NEG_Z * distance };
        scene.add(PrimitiveShape::Sphere, Vec3::splat(0.02 * distance), place, Quat::IDENTITY, lamp);
        if in_mirror {
            let mirror = Material { base_color: Vec3::ONE, roughness: 0.0, metallic: 1.0, ..Material::default() };
            scene.add(PrimitiveShape::Cube, Vec3::new(3.0, 3.0, 0.01), Vec3::NEG_Z * 2.0, Quat::from_rotation_y(PI / 4.0), mirror);
        }
        let pixels = harness.render(&scene, &exact(1), SIZE, 512);
        let at = |i: usize| ((i as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0) * edge;
        let (mut light, mut moment) = (0.0, 0.0);
        for (i, pixel) in pixels.iter().enumerate() {
            let (x, y) = (at(i % SIZE as usize), at(i / SIZE as usize));
            light += pixel.element_mean();
            moment += pixel.element_mean() * (x * x + y * y);
        }
        (light, moment / light)
    };
    let lens = DepthOfField { enabled: true, focus_distance: 4.0, lens_width: 0.4, ..DepthOfField::default() };
    for in_mirror in [false, true] {
        for distance in [2.4, 4.0, 8.0] {
            let (sharp_light, sharp) = picture(distance, in_mirror, DepthOfField::default());
            let (light, blurred) = picture(distance, in_mirror, lens.clone());
            let what = format!("a lamp at {distance}, in a mirror: {in_mirror}");
            assert_close(light, sharp_light, 0.03, &what);
            // Every point becomes a disc, whose variance is half of its radius squared.
            let radius = (2.0 * (blurred - sharp)).max(0.0).sqrt();
            let expected = 0.5 * lens.lens_width * (1.0 / distance - 1.0 / lens.focus_distance).abs();
            assert!((radius - expected).abs() < 0.0015, "{what}: got a radius of {radius}, expected {expected}");
        }
    }
}
