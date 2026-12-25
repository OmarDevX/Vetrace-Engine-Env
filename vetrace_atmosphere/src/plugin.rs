use std::any::Any;
use std::error::Error;

use glam::Vec3;
use vetrace_core::{ComponentManager, Engine, Entity, GlobalTransform, Plugin, Stage};
use vetrace_render::{CubemapHandle, DirectionalLight, EnvironmentCubemap, RenderAssets, SkySun, DEFAULT_SUN_DIRECTION};

use crate::cubemap::paint;
use crate::scattering::{smoothstep, Air};
use crate::Atmosphere;

/// Paints the sky for the first enabled [`Atmosphere`].
#[derive(Default)]
pub struct AtmospherePlugin {
    air: Option<(Atmosphere, Air)>,
    painted: Option<Painted>,
    /// Where the sun was in the last frame.
    sun: Vec3,
}

/// The sky in use, and what it was painted for.
struct Painted {
    cubemap: CubemapHandle,
    atmosphere: Atmosphere,
    sun: Vec3,
    light: Vec3,
    /// What became of the sun's light.
    tint: Vec3,
}

struct Sun {
    entity: Option<Entity>,
    /// Towards it.
    direction: Vec3,
    /// Color and intensity.
    light: Vec3,
}

/// Cosine of how far the sun may move before the sky follows, about a fifth of a
/// degree. Painting takes a few milliseconds.
const STEP: f32 = 0.999_994;

impl Plugin for AtmospherePlugin {
    fn name(&self) -> &'static str { "atmosphere" }
    fn dependencies(&self) -> Vec<&'static str> { vec!["render"] }
    /// After everything has moved and world transforms are up to date.
    fn update_stage(&self) -> Stage { Stage::RenderExtract }

    fn initialize(&mut self, engine: &mut Engine) -> Result<(), Box<dyn Error>> {
        if let Some(components) = engine.get_resource_mut::<ComponentManager>() {
            components.register_reflected::<Atmosphere>();
        }
        Ok(())
    }

    fn update(&mut self, engine: &mut Engine, _dt: f32) -> Result<(), Box<dyn Error>> {
        let atmosphere = engine
            .raw_world()
            .query::<Atmosphere>()
            .into_iter()
            .filter(|(_, atmosphere)| atmosphere.enabled)
            .min_by_key(|(entity, _)| *entity)
            .map(|(_, atmosphere)| atmosphere.clone());
        let Some(atmosphere) = atmosphere else {
            self.clear(engine);
            return Ok(());
        };
        let sun = find_sun(engine);
        let resting = sun.direction == std::mem::replace(&mut self.sun, sun.direction);

        if self.air.as_ref().is_none_or(|(old, _)| *old != atmosphere) {
            self.air = Some((atmosphere.clone(), Air::new(&atmosphere)));
        }
        let Some((_, air)) = &self.air else { return Ok(()); };
        let up_to_date = self.painted.as_ref().is_some_and(|painted| {
            let still = painted.sun == sun.direction || (!resting && painted.sun.dot(sun.direction) > STEP);
            still && painted.atmosphere == atmosphere && painted.light == sun.light
        });
        let Some(assets) = engine.get_resource_mut::<RenderAssets>() else { return Ok(()); };
        let kept = self.painted.as_ref().map(|painted| painted.cubemap).filter(|sky| assets.cubemaps.contains_key(&sky.0));
        let (cubemap, tint) = match (kept, &self.painted) {
            (Some(cubemap), Some(painted)) if up_to_date => (cubemap, painted.tint),
            _ => {
                let sky = air.sky(sun.direction);
                let adapted = sky.adapted(atmosphere.adaptation);
                let brightness = adapted * atmosphere.sky_brightness.max(0.0);
                let tint = air.sun_transmittance(sun.direction) * adapted;
                // Comes with dusk, while the sun sinks eight degrees below the horizon.
                let night = 1.0 - smoothstep(-0.14, 0.0, sun.direction.y);
                let mut sky = paint(&sky, sun.light * brightness, atmosphere.night_color.max(Vec3::ZERO) * night);
                let cubemap = match kept {
                    Some(cubemap) => {
                        sky.revision = assets.cubemaps[&cubemap.0].revision + 1;
                        assets.cubemaps.insert(cubemap.0, sky);
                        cubemap
                    }
                    None => assets.insert_cubemap(sky),
                };
                self.painted = Some(Painted { cubemap, atmosphere: atmosphere.clone(), sun: sun.direction, light: sun.light, tint });
                (cubemap, tint)
            }
        };
        engine.insert_resource(EnvironmentCubemap {
            enabled: true,
            primary: Some(cubemap),
            diffuse_ibl: true,
            sun: Some(SkySun {
                light: sun.entity,
                tint,
                angular_radius: atmosphere.sun_size.max(0.0).to_radians() * 0.5,
            }),
            ..EnvironmentCubemap::default()
        });
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

impl AtmospherePlugin {
    /// Takes the sky away once nothing asks for it.
    fn clear(&mut self, engine: &mut Engine) {
        self.air = None;
        let Some(painted) = self.painted.take() else { return; };
        if let Some(assets) = engine.get_resource_mut::<RenderAssets>() { assets.cubemaps.remove(&painted.cubemap.0); }
        if let Some(environment) = engine.get_resource_mut::<EnvironmentCubemap>() {
            if environment.primary == Some(painted.cubemap) { *environment = EnvironmentCubemap::default(); }
        }
    }
}

/// The brightest directional light, or the one that scenes without lights get.
fn find_sun(engine: &Engine) -> Sun {
    let light_of = |light: &DirectionalLight| light.color.max(Vec3::ZERO) * light.intensity.max(0.0);
    engine
        .raw_world()
        .query::<DirectionalLight>()
        .into_iter()
        .map(|(entity, light)| (entity, light, light_of(light)))
        .max_by(|(a, _, one), (b, _, other)| one.dot(Vec3::ONE).total_cmp(&other.dot(Vec3::ONE)).then(b.cmp(a)))
        .map_or(
            Sun { entity: None, direction: -DEFAULT_SUN_DIRECTION.normalize(), light: Vec3::ONE },
            |(entity, light, color)| {
                let rotation = engine.raw_world().get::<GlobalTransform>(entity).map(|transform| transform.rotation).unwrap_or_default();
                Sun {
                    entity: Some(entity),
                    direction: -(rotation * light.direction).try_normalize().unwrap_or(Vec3::NEG_Y),
                    light: color,
                }
            },
        )
}
