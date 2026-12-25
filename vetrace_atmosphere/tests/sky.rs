use glam::Vec3;
use half::f16;
use vetrace_atmosphere::{Atmosphere, AtmospherePlugin};
use vetrace_core::{Actor, Engine, Plugin};
use vetrace_render::{build_render_frame, CubemapAsset, DirectionalLight, EnvironmentCubemap, RenderAssets, RenderPlugin};

struct Scene {
    engine: Engine,
    plugin: AtmospherePlugin,
    sky: Actor,
}

/// Real light, unlike the defaults.
fn real_air() -> Atmosphere { Atmosphere { adaptation: 0.0, ..Default::default() } }

/// A scene whose sun stands at a height in degrees, towards +X.
fn scene(height: f32) -> Scene {
    let mut engine = Engine::new();
    let mut plugin = AtmospherePlugin::default();
    RenderPlugin::headless().initialize(&mut engine).unwrap();
    plugin.initialize(&mut engine).unwrap();
    let light = DirectionalLight { direction: sunlight(height), intensity: 3.0, ..Default::default() };
    let sky = engine.spawn_actor("sky").with(real_air()).with(light).build();
    let mut scene = Scene { engine, plugin, sky };
    scene.update();
    scene
}

fn sunlight(height: f32) -> Vec3 {
    let (sine, cosine) = height.to_radians().sin_cos();
    -Vec3::new(cosine, sine, 0.0)
}

impl Scene {
    fn update(&mut self) { self.plugin.update(&mut self.engine, 0.016).unwrap(); }

    fn cubemap(&self) -> &CubemapAsset {
        let handle = self.engine.get_resource::<EnvironmentCubemap>().unwrap().primary.unwrap();
        &self.engine.get_resource::<RenderAssets>().unwrap().cubemaps[&handle.0]
    }

    /// The sky's colour in a direction along an axis or between two.
    fn color(&self, direction: Vec3) -> Vec3 { look_up(self.cubemap(), 0, direction) }

    /// What a white surface facing there gets from the sky.
    fn ambient(&self, direction: Vec3) -> Vec3 { look_up(self.cubemap(), 8, direction) }

    fn sun_color(&self) -> Vec3 { build_render_frame(&self.engine).directional_lights[0].color }
}

fn look_up(cubemap: &CubemapAsset, level: usize, direction: Vec3) -> Vec3 {
    let size = cubemap.face_size as usize >> level;
    let d = direction / direction.abs().max_element();
    let (face, u, v) = if d.x == 1.0 { (0, -d.z, -d.y) }
        else if d.x == -1.0 { (1, d.z, -d.y) }
        else if d.y == 1.0 { (2, d.x, d.z) }
        else if d.y == -1.0 { (3, d.x, -d.z) }
        else if d.z == 1.0 { (4, d.x, -d.y) }
        else { (5, -d.x, -d.y) };
    let texel = |at: f32| (((at + 1.0) * 0.5 * size as f32) as usize).min(size - 1);
    let index = ((face * size + texel(v)) * size + texel(u)) * 4;
    let level = cubemap.prefiltered_mip_rgba16f(level).unwrap();
    let value = |channel: usize| f16::from_bits(level[index + channel]).to_f32();
    Vec3::new(value(0), value(1), value(2))
}

#[test]
fn days_are_blue_and_sunsets_red() {
    let day = scene(50.0);
    let up = day.color(Vec3::Y);
    assert!(up.z > up.y && up.y > up.x * 1.3, "the sky at noon is {up}");
    // As bright as photographs have it: a clear sky has up to about a fifth of
    // the brightness of white paper in the sun.
    let paper = 3.0 / std::f32::consts::PI;
    assert!((0.03..0.4).contains(&(up.y / paper)), "{up}");
    assert!(day.sun_color().min_element() > 0.6, "{}", day.sun_color());

    let dusk = scene(1.0);
    let glow = dusk.color(Vec3::new(1.0, 0.03, 0.0));
    assert!(glow.x > glow.z * 2.0, "towards the setting sun it is {glow}");
    let away = dusk.color(Vec3::new(-0.2, 1.0, 0.0));
    assert!(away.z > away.x, "overhead it is {away}");
    let sun = dusk.sun_color();
    assert!(sun.x > sun.z * 5.0 && sun.x < 0.6, "the setting sun is {sun}");
}

#[test]
fn eyes_adapt_to_evenings_but_not_to_noon() {
    for (height, brighter) in [(90.0, 1.0..1.05), (30.0, 1.1..1.8), (0.0, 3.0..12.0)] {
        let mut scene = scene(height);
        let real = scene.color(Vec3::Y);
        scene.sky.insert(&mut scene.engine, Atmosphere::default()).unwrap();
        scene.update();
        let ratio = scene.color(Vec3::Y).z / real.z;
        assert!(brighter.contains(&ratio), "{ratio} at {height} degrees");
    }
}

#[test]
fn the_sun_sets() {
    let mut scene = scene(-10.0);
    assert_eq!(scene.sun_color(), Vec3::ZERO);
    assert!(build_render_frame(&scene.engine).environment.unwrap().sun.is_none());
    let night = scene.color(Vec3::Y);
    assert!(night.max_element() > 0.0 && night.max_element() < 0.05, "{night}");

    // Turning the light brings the day back.
    let revision = scene.cubemap().revision;
    scene.sky.component_mut::<DirectionalLight>(&mut scene.engine).unwrap().direction = sunlight(40.0);
    scene.update();
    assert!(scene.cubemap().revision > revision);
    assert!(scene.color(Vec3::Y).z > 0.05);
    let sun = build_render_frame(&scene.engine).environment.unwrap().sun.unwrap();
    assert!((sun.direction + sunlight(40.0)).length() < 1.0e-4);
}

#[test]
fn the_sky_lights_surfaces_from_all_around() {
    let scene = scene(40.0);
    let (up, down) = (scene.ambient(Vec3::Y), scene.ambient(Vec3::NEG_Y));
    assert!(up.z > up.x, "from above comes blue light: {up}");
    assert!(down.x > down.z, "from below comes the ground's: {down}");
    let (sunny, shady) = (scene.ambient(Vec3::X), scene.ambient(Vec3::NEG_X));
    assert!(sunny.x > shady.x);
}

#[test]
fn other_planets_have_other_skies() {
    let mut scene = scene(40.0);
    let mars = Atmosphere { air_color: Vec3::new(1.0, 0.5, 0.25), ..real_air() };
    scene.sky.insert(&mut scene.engine, mars).unwrap();
    scene.update();
    let up = scene.color(Vec3::Y);
    assert!(up.x > up.z, "{up}");

    let space = Atmosphere { air: 0.0, haze: 0.0, ozone: 0.0, ..real_air() };
    scene.sky.insert(&mut scene.engine, space).unwrap();
    scene.update();
    assert!(scene.color(Vec3::Y).max_element() < 0.01);
    assert!((scene.sun_color() - Vec3::ONE).abs().max_element() < 0.01, "{}", scene.sun_color());
}

#[test]
fn a_sky_stays_until_it_is_removed_and_leaves_nothing_behind() {
    let mut scene = scene(40.0);
    let revision = scene.cubemap().revision;
    scene.update();
    assert_eq!(scene.cubemap().revision, revision);

    scene.sky.component_mut::<Atmosphere>(&mut scene.engine).unwrap().enabled = false;
    scene.update();
    assert!(!scene.engine.get_resource::<EnvironmentCubemap>().unwrap().enabled);
    assert!(scene.engine.get_resource::<RenderAssets>().unwrap().cubemaps.is_empty());
    assert_eq!(scene.sun_color(), Vec3::ONE);
}
