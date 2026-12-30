//! What particles can do: a campfire and explosions, fireworks, rain, snow, and
//! some magic.
//!
//! `cargo run --release -p vetrace_raytracing --example particles`
//!
//! `--show 2` starts with the second scene. `--denoised`, `--dlss` or `--raster`
//! starts in that view. `--many N` adds an emitter with N particles, which rays
//! only hit with `--many-ray-traced`.
//! `--step 0.016` advances every frame by that many seconds, however long it
//! took. With `--features profiler`, `--profile` prints what takes the time.
//!
//! Controls: mouse + W/A/S/D to fly, 1 to 5 switch scenes, E sets off another
//! effect, R switches between path tracing and the normal renderer, V cycles the
//! path tracing modes, Escape quits.

use std::error::Error;
use std::time::Instant;

use glam::{Quat, Vec3, Vec4};
use vetrace_core::{Actor, App, AppBuilder, DebugTextOverlayPanel, Engine, InputState, Transform};
use vetrace_particles::{
    Curve, EmitterShape, EmitterTrigger, Gradient, ParticleBundle, ParticleCollision, ParticleEmitter, ParticleForm,
    Particles, ParticlesPlugin,
};
use vetrace_physics::{Collider, RapierPhysicsPlugin, StaticBody};
use vetrace_raytracing::{RaytracingMode, RaytracingPlugin, RaytracingSettings};
use vetrace_render::*;

const SCENES: [&str; 5] = ["Campfire", "Fireworks", "Rain", "Snow", "Magic"];

#[derive(Default)]
struct Demo {
    controller: FreeFlightCameraController,
    scene: usize,
    moon: Option<Actor>,
    /// What the current scene added.
    actors: Vec<Actor>,
    /// Effects that start again every few seconds.
    repeating: Vec<Actor>,
    next_repeat: f32,
    next_event: f32,
    events: u32,
    many: u32,
    many_ray_traced: bool,
    last_frame: Option<Instant>,
    frame_seconds: f32,
}

fn at(x: f32, y: f32, z: f32) -> Transform { Transform { translation: Vec3::new(x, y, z), ..Transform::default() } }

/// A block to light, and for particles to land on.
fn block(engine: &mut Engine, size: Vec3, place: Transform, color: Vec3) {
    let shape = Shape { primitive: PrimitiveShape::Cube, size };
    let material = Material { base_color: color, roughness: 0.85, ..Material::default() };
    let renderable = Renderable { visible: true, ..Renderable::default() };
    let collider = Collider { half_extents: size * 0.5, ..Collider::default() };
    engine.spawn_actor("block").with(place).with(StaticBody::default()).with(collider).bundle(RenderBundle { shape, material, renderable }).build();
}

/// A fireball with sparks, smoke and flying stones, all of which clean up after
/// themselves.
fn explode(engine: &mut Engine, place: Transform) {
    engine.spawn_actor("fireball").with(place.clone()).bundle(ParticleBundle::explosion()).build();

    let mut sparks = ParticleBundle::sparks();
    sparks.emitter = ParticleEmitter { burst: 120, spread: 100.0, max_speed: 11.0, despawn_when_done: true, ..sparks.emitter };
    engine.spawn_actor("explosion sparks").with(place.clone()).bundle(sparks).build();

    let mut smoke = ParticleBundle::smoke();
    smoke.emitter = ParticleEmitter {
        rate: 0.0,
        burst: 18,
        shape: EmitterShape::Sphere,
        shape_size: Vec3::splat(1.6),
        max_lifetime: 3.5,
        despawn_when_done: true,
        ..smoke.emitter
    };
    engine.spawn_actor("explosion smoke").with(place.clone()).bundle(smoke).build();

    // Copies of the entity's own shape, which leave smoke of their own.
    let stones = ParticleEmitter {
        form: ParticleForm::Mesh,
        rate: 0.0,
        burst: 26,
        spread: 75.0,
        min_speed: 2.5,
        max_speed: 7.5,
        min_lifetime: 2.5,
        max_lifetime: 4.0,
        gravity: Vec3::NEG_Y * 9.8,
        collision: ParticleCollision::Bounce,
        bounce: 0.35,
        friction: 0.5,
        size: 1.0,
        size_variation: 0.7,
        size_over_life: Curve::new([[0.0, 1.0], [0.85, 1.0], [1.0, 0.0]]),
        color_over_life: Gradient::constant(Vec4::ONE),
        start_angle: 180.0,
        spin: 700.0,
        despawn_when_done: true,
        ..ParticleEmitter::default()
    };
    let stone = Shape { primitive: PrimitiveShape::Cube, size: Vec3::new(0.17, 0.12, 0.14) };
    let rock = Material { base_color: Vec3::new(0.32, 0.29, 0.26), roughness: 0.95, ..Material::default() };
    let stones = engine.spawn_actor("stones").with(place).with(stones).with(stone).with(rock).build();
    let mut wisps = ParticleBundle::smoke();
    wisps.emitter = ParticleEmitter {
        trigger: EmitterTrigger::ParentFlight,
        rate: 12.0,
        shape: EmitterShape::Point,
        min_lifetime: 0.5,
        max_lifetime: 0.9,
        min_speed: 0.0,
        max_speed: 0.2,
        size: 0.4,
        ..wisps.emitter
    };
    child(engine, stones, wisps);
}

/// Gives an emitter another one that its particles trigger.
fn child(engine: &mut Engine, parent: Actor, bundle: ParticleBundle) {
    let child = engine.spawn_actor("triggered").with(Transform::default()).bundle(bundle).build();
    child.set_parent(engine, parent).expect("both were just spawned");
}

fn additive(strength: f32) -> Material {
    Material { alpha_mode: AlphaMode::Additive, base_color: Vec3::ZERO, emissive: Vec3::splat(strength), ..Material::default() }
}

/// A rocket that leaves sparks, ends in a ball of stars with trails, which
/// crackle as they go out.
fn firework(engine: &mut Engine, place: Transform, color: [f32; 3]) {
    let fade = |a: f32| Gradient::new([[0.0, 1.0, 1.0, 1.0, 1.0], [a, 1.0, 1.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0, 0.0]]);
    let rocket = ParticleEmitter {
        rate: 0.0,
        burst: 1,
        despawn_when_done: true,
        spread: 9.0,
        min_speed: 9.0,
        max_speed: 11.0,
        min_lifetime: 0.85,
        max_lifetime: 1.05,
        gravity: Vec3::NEG_Y * 5.0,
        size: 0.12,
        trail: 0.25,
        start_color: Gradient::constant(Vec4::new(1.0, 0.7, 0.35, 1.0)),
        color_over_life: Gradient::constant(Vec4::ONE),
        ..ParticleEmitter::default()
    };
    let rocket = engine.spawn_actor("rocket").with(place).with(rocket).with(additive(3.0)).build();

    let mut exhaust = ParticleBundle::sparks();
    exhaust.emitter = ParticleEmitter { trigger: EmitterTrigger::ParentFlight, rate: 160.0, spread: 180.0, min_speed: 0.1, max_speed: 0.6, size: 0.025, ..exhaust.emitter };
    child(engine, rocket, exhaust);

    let [red, green, blue] = color;
    let stars = ParticleEmitter {
        trigger: EmitterTrigger::ParentDeath,
        burst: 130,
        max_particles: 2000,
        spread: 180.0,
        min_speed: 4.2,
        max_speed: 5.0,
        min_lifetime: 1.0,
        max_lifetime: 1.6,
        gravity: Vec3::NEG_Y * 1.6,
        drag: 1.7,
        size: 0.13,
        trail: 0.35,
        start_color: Gradient::new([[0.0, red, green, blue, 1.0], [1.0, 0.12 + red * 0.88, 0.12 + green * 0.88, 0.12 + blue * 0.88, 1.0]]),
        color_over_life: fade(0.6),
        ..ParticleEmitter::default()
    };
    let light = EmissiveLightEmitter { intensity: 14.0, range: 40.0, ..EmissiveLightEmitter::default() };
    let stars = engine.spawn_actor("stars").with(Transform::default()).with(stars).with(additive(2.4)).with(light).build();
    stars.set_parent(engine, rocket).expect("both were just spawned");

    let crackle = ParticleEmitter {
        trigger: EmitterTrigger::ParentDeath,
        burst: 5,
        max_particles: 3000,
        spread: 180.0,
        min_speed: 0.3,
        max_speed: 1.4,
        min_lifetime: 0.1,
        max_lifetime: 0.35,
        size: 0.05,
        color_over_life: fade(0.5),
        ..ParticleEmitter::default()
    };
    child(engine, stars, ParticleBundle { emitter: crackle, material: additive(5.0), light: None });
}

/// Four pictures next to each other: a square, a disc, a triangle and a star.
fn scraps() -> TextureAsset {
    const SIDE: u32 = 48;
    let inside = |picture: u32, x: f32, y: f32| match picture {
        0 => x.abs().max(y.abs()) < 0.7,
        1 => x.hypot(y) < 0.75,
        2 => y < 0.6 && y > -0.8 + x.abs() * 1.9,
        _ => {
            let angle = (y.atan2(x) + 0.314).rem_euclid(1.2566) - 0.628;
            x.hypot(y) < 0.36 / (angle.abs() * 1.15 + 0.42).powf(1.3) * 0.62
        }
    };
    let rgba8 = (0..SIDE * SIDE * 4)
        .flat_map(|i| {
            let (x, y) = (i % (SIDE * 4), i / (SIDE * 4));
            let center = |v: u32| (v as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
            [255, 255, 255, if inside(x / SIDE, center(x % SIDE), center(y)) { 255 } else { 0 }]
        })
        .collect();
    TextureAsset { name: "scraps".into(), width: SIDE * 4, height: SIDE, rgba8, ..TextureAsset::default() }
}

/// Soap bubbles: `lightmap_uv` holds how much of a particle's life is over, and
/// a number of its own.
const BUBBLE: &str = r#"
struct FragmentInput {
    @location(0) world_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) tangent: vec4<f32>,
    @location(5) lightmap_uv: vec2<f32>,
};

@fragment
fn fs_main(input: FragmentInput) -> @location(0) vec4<f32> {
    let place = input.uv * 2.0 - 1.0;
    let distance = length(place);
    if (distance > 1.0) { discard; }
    let rim = pow(distance, 5.0);
    let phase = distance * 5.0 + place.y * 2.0 + input.lightmap_uv.x * 9.0 + input.lightmap_uv.y * 6.28;
    let film = 0.5 + 0.5 * cos(phase + vec3<f32>(0.0, 2.1, 4.2));
    let shine = smoothstep(0.2, 0.0, length(place - vec2<f32>(-0.4, -0.45)));
    let edge = smoothstep(1.0, 0.96, distance);
    return vec4<f32>(screen_color(film * (0.3 + rim) + shine), (0.06 + rim * 0.75 + shine) * edge * input.color.a);
}
"#;

impl App for Demo {
    fn setup(&mut self, engine: &mut Engine) {
        engine.insert_resource(DebugTextOverlayPanel { enabled: true, title: "Particles".into(), ..Default::default() });
        let moon = DirectionalLight {
            direction: Vec3::new(0.5, -0.7, -0.45),
            color: Vec3::new(0.55, 0.68, 1.0),
            intensity: 0.35,
            shadow_mode: ShadowMode::Soft,
            ..DirectionalLight::default()
        };
        self.moon = Some(engine.spawn_actor("moon").with(Transform::default()).with(moon).build());

        block(engine, Vec3::new(40.0, 0.2, 40.0), at(0.0, -0.1, 0.0), Vec3::new(0.3, 0.29, 0.27));
        block(engine, Vec3::new(9.0, 3.0, 0.4), at(0.0, 1.5, -3.2), Vec3::new(0.5, 0.42, 0.36));
        for (x, z, height) in [(-2.9, -0.9, 1.5), (1.2, -1.5, 0.9), (3.4, 0.3, 1.2), (-0.7, 1.5, 0.35)] {
            block(engine, Vec3::new(0.45, height, 0.45), at(x, height * 0.5, z), Vec3::new(0.55, 0.52, 0.48));
        }
        for turn in 0..5 {
            let rotation = Quat::from_rotation_y(turn as f32 * 1.257) * Quat::from_rotation_z(1.2);
            let place = Transform { rotation, ..at(-1.0, 0.1, 0.2) };
            block(engine, Vec3::new(0.1, 0.75, 0.1), place, Vec3::new(0.16, 0.1, 0.06));
        }

        if self.many > 0 {
            let emitter = ParticleEmitter {
                rate: self.many as f32 / 2.0,
                prewarm: 2.0,
                max_particles: self.many,
                shape: EmitterShape::Box,
                shape_size: Vec3::new(8.0, 0.1, 5.0),
                min_lifetime: 2.0,
                size: 0.03,
                turbulence: 1.0,
                ray_traced: self.many_ray_traced,
                ..ParticleEmitter::default()
            };
            engine.spawn_actor("many").with(at(0.0, 0.0, 0.0)).bundle(ParticleBundle { emitter, ..ParticleBundle::default() }).build();
        }
        self.show(engine, self.scene);
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        let now = Instant::now();
        if let Some(last) = self.last_frame.replace(now) {
            let seconds = (now - last).as_secs_f32();
            self.frame_seconds += (seconds - self.frame_seconds) * if self.frame_seconds == 0.0 { 1.0 } else { 0.05 };
        }
        let input = engine.get_resource::<InputState>().cloned().unwrap_or_default();
        if input.was_key_pressed("Escape") || input.quit_requested() { engine.stop(); }
        if let Some(camera) = engine.get_resource_mut::<Camera>() { self.controller.update(&input, camera, dt); }
        if let Some(settings) = engine.get_resource_mut::<RaytracingSettings>() {
            if input.was_key_pressed("R") { settings.enabled = !settings.enabled; }
            if input.was_key_pressed("V") {
                settings.mode = match settings.mode {
                    RaytracingMode::Reference => RaytracingMode::Denoised,
                    RaytracingMode::Denoised => RaytracingMode::Dlss,
                    _ => RaytracingMode::Reference,
                };
            }
        }

        for scene in 0..SCENES.len() {
            if input.was_key_pressed(&(scene + 1).to_string()) { self.show(engine, scene); }
        }

        self.next_repeat -= dt;
        if self.next_repeat <= 0.0 {
            self.next_repeat = 3.0;
            // Emitting again repeats the burst.
            for actor in &self.repeating {
                if let Some(emitter) = actor.get_component_mut::<ParticleEmitter>(engine) { emitter.emitting = true; }
            }
        }
        self.next_event -= dt;
        if self.next_event <= 0.0 || input.was_key_pressed("E") {
            self.events += 1;
            let turn = self.events as f32 * 2.4;
            self.next_event = match self.scene {
                0 => {
                    explode(engine, at(1.9 + turn.sin() * 1.1, 1.1, -0.6));
                    5.0
                }
                1 => {
                    let color = [[1.0, 0.12, 0.08], [0.15, 0.45, 1.0], [0.2, 1.0, 0.25], [1.0, 0.45, 0.05], [0.8, 0.15, 1.0]];
                    firework(engine, at(turn.sin() * 2.5, 0.1, -1.0), color[self.events as usize % color.len()]);
                    0.9
                }
                _ => f32::INFINITY,
            };
        }

        let count: usize = engine.raw_world().query::<Particles>().iter().map(|(_, particles)| particles.count()).sum();
        if let Some(panel) = engine.get_resource_mut::<DebugTextOverlayPanel>() {
            panel.subtitle = format!("{}, {count} particles", SCENES[self.scene]);
            panel.status = format!("{:.0} fps", 1.0 / self.frame_seconds.max(1.0e-6));
            panel.controls = vec!["WASD + mouse: fly, 1 to 5: scenes, E: another".into(), "R: path tracing, V: view mode, Esc: quit".into()];
        }
    }
}

impl Demo {
    fn show(&mut self, engine: &mut Engine, scene: usize) {
        for actor in self.actors.drain(..) { actor.despawn(engine); }
        self.repeating.clear();
        (self.scene, self.next_repeat, self.next_event) = (scene, 0.4, if scene == 1 { 0.2 } else { 1.8 });
        // Fireworks need some distance, and falling weather some daylight.
        let (position, target) = if scene == 1 { ((0.0, 1.6, 13.0), (0.0, 5.0, 0.0)) } else { ((0.3, 1.9, 6.8), (0.2, 1.1, 0.0)) };
        self.controller = FreeFlightCameraController::default();
        engine.insert_resource(Camera { position: position.into(), target: target.into(), ..Camera::default() });
        let (light, ambient, sky) = match SCENES[scene] {
            "Rain" => (0.7, 0.55, [0.1, 0.12, 0.14, 1.0]),
            "Snow" => (1.3, 0.6, [0.2, 0.24, 0.3, 1.0]),
            _ => (0.35, 0.08, [0.012, 0.018, 0.04, 1.0]),
        };
        if let Some(moon) = self.moon.and_then(|moon| moon.get_component_mut::<DirectionalLight>(engine)) { moon.intensity = light; }
        if let Some(settings) = engine.get_resource_mut::<RenderSettings>() {
            (settings.ambient_fallback_scale, settings.clear_color) = (ambient, sky);
        }
        let actors = &mut self.actors;
        match SCENES[scene] {
            "Campfire" => {
                actors.push(engine.spawn_actor("fire").with(at(-1.0, 0.25, 0.2)).bundle(ParticleBundle::fire()).build());
                actors.push(engine.spawn_actor("smoke").with(at(-1.0, 1.2, 0.2)).bundle(ParticleBundle::smoke()).build());
                let sparks = engine.spawn_actor("sparks").with(at(1.2, 0.95, -1.5)).bundle(ParticleBundle::sparks()).build();
                actors.push(sparks);
                self.repeating.push(sparks);
            }
            "Rain" => {
                let rain = engine.spawn_actor("rain").with(at(0.0, 9.0, 0.0)).bundle(ParticleBundle::rain()).build();
                actors.push(rain);
                let splash = ParticleEmitter {
                    trigger: EmitterTrigger::ParentCollision,
                    burst: 3,
                    max_particles: 3000,
                    spread: 50.0,
                    min_speed: 0.4,
                    max_speed: 1.3,
                    min_lifetime: 0.12,
                    max_lifetime: 0.3,
                    gravity: Vec3::NEG_Y * 9.8,
                    size: 0.022,
                    color_over_life: Gradient::new([[0.0, 0.8, 0.86, 0.95, 0.7], [1.0, 0.8, 0.86, 0.95, 0.0]]),
                    ..ParticleEmitter::default()
                };
                child(engine, rain, ParticleBundle { emitter: splash, ..ParticleBundle::default() });
            }
            "Snow" => {
                actors.push(engine.spawn_actor("snow").with(at(0.0, 6.0, 0.0)).bundle(ParticleBundle::snow()).build());
            }
            "Magic" => {
                actors.push(engine.spawn_actor("magic").with(at(-1.6, 1.3, 0.4)).bundle(ParticleBundle::magic()).build());

                let mut confetti = ParticleBundle::confetti();
                confetti.material.base_color_texture =
                    engine.get_resource_mut::<RenderAssets>().map(|assets| assets.insert_texture(scraps()));
                confetti.material.alpha_mode = AlphaMode::Mask;
                confetti.emitter = ParticleEmitter { sheet_columns: 4, sheet_cycles: 0.0, sheet_random_start: true, ..confetti.emitter };
                let confetti = engine.spawn_actor("confetti").with(at(1.2, 0.95, -1.5)).bundle(confetti).build();
                actors.push(confetti);
                self.repeating.push(confetti);

                let bubbles = ParticleEmitter {
                    rate: 5.0,
                    shape: EmitterShape::Disc,
                    spread: 25.0,
                    min_lifetime: 4.0,
                    max_lifetime: 6.0,
                    min_speed: 0.3,
                    max_speed: 0.6,
                    turbulence: 0.35,
                    size: 0.42,
                    size_variation: 0.6,
                    size_over_life: Curve::new([[0.0, 0.0], [0.1, 1.0], [1.0, 1.0]]),
                    color_over_life: Gradient::new([[0.0, 1.0, 1.0, 1.0, 1.0], [0.97, 1.0, 1.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0, 0.0]]),
                    ..ParticleEmitter::default()
                };
                let shader = CustomShaderMaterial {
                    shader_id: "bubble".into(),
                    wgsl_source: Some(BUBBLE.into()),
                    vertex_interface: CustomShaderVertexInterface::Full,
                    cull_mode: CustomShaderCullMode::None,
                    render_bucket: CustomShaderRenderBucket::Transparent,
                    depth_write: false,
                    ..CustomShaderMaterial::default()
                };
                actors.push(engine.spawn_actor("bubbles").with(at(2.6, 0.4, 0.8)).with(bubbles).with(shader).build());
            }
            _ => {}
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut demo = Demo::default();
    let mut raytracing = RaytracingSettings { mode: RaytracingMode::Denoised, ..RaytracingSettings::default() };
    let mut step = None;
    #[cfg(feature = "profiler")]
    let mut profile = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--denoised" => raytracing.mode = RaytracingMode::Denoised,
            "--dlss" => raytracing.mode = RaytracingMode::Dlss,
            "--raster" => raytracing.enabled = false,
            "--show" => {
                let scene: usize = args.next().ok_or("--show needs a number")?.parse()?;
                demo.scene = scene.clamp(1, SCENES.len()) - 1;
            }
            "--many-ray-traced" => demo.many_ray_traced = true,
            "--many" => demo.many = args.next().ok_or("--many needs a number")?.parse()?,
            #[cfg(feature = "profiler")]
            "--profile" => profile = true,
            "--step" => step = Some(args.next().ok_or("--step needs a number of seconds")?.parse()?),
            other => return Err(format!("unknown option `{other}`").into()),
        }
    }
    let settings = RenderSettings {
        title: "Vetrace particles".into(),
        cursor_grab: true,
        cursor_visible: false,
        ..RenderSettings::default()
    };
    let mut app = AppBuilder::new();
    #[cfg(feature = "profiler")]
    if profile {
        use vetrace_profiler::{ProfilerConfig, ProfilerPlugin, ProfilerUiMode};
        app = app.add_plugin(ProfilerPlugin::new(ProfilerConfig { ui_mode: ProfilerUiMode::Overlay, ..ProfilerConfig::default() }));
    }
    let mut app = app
        .insert_resource(settings)
        .add_plugin(RenderPlugin::new())
        .add_plugin(RapierPhysicsPlugin::new())
        .add_plugin(ParticlesPlugin::new())
        .add_plugin(RaytracingPlugin::new(raytracing))
        .build(demo);
    app.initialize()?;
    let mut last = Instant::now();
    while app.engine().is_running() {
        let now = Instant::now();
        let elapsed = (now - std::mem::replace(&mut last, now)).as_secs_f32().min(0.25);
        app.run_frame(step.unwrap_or(elapsed))?;
    }
    app.shutdown();
    Ok(())
}
