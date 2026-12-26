use std::any::Any;
use std::collections::HashMap;
use std::error::Error;
use std::time::Instant;

use vetrace_core::{Actor, ComponentManager, Engine, Entity, GlobalTransform, Plugin, Stage, Transform};
use vetrace_render::{BatchForm, ParticleBatch, RenderAssets, TextureAsset, TextureHandle};

use crate::simulation::{Event, Obstacles, Surroundings};
use crate::{EmitterTrigger, ParticleEmitter, ParticleForm, Particles};

/// Simulates every [`ParticleEmitter`] and hands the result to the renderer.
#[derive(Default)]
pub struct ParticlesPlugin {
    /// The soft round picture for emitters whose material has no texture.
    dot: Option<TextureHandle>,
    /// When the last frame of a preview was.
    previewed: Option<Instant>,
}

/// Insert this as a resource to see effects while the game is paused, as
/// editors do. Emitters then keep their settings and entities stay, and effects
/// that end are repeated.
#[derive(Clone, Copy, Debug, Default)]
pub struct ParticlePreview;

/// Seconds between repetitions in a preview.
const PREVIEW_REST: f32 = 0.7;

impl ParticlesPlugin {
    pub fn new() -> Self { Self::default() }

    fn dot(&mut self, engine: &mut Engine) -> Option<TextureHandle> {
        let assets = engine.get_resource_mut::<RenderAssets>()?;
        let kept = self.dot.filter(|dot| assets.textures.contains_key(&dot.0));
        self.dot = Some(kept.unwrap_or_else(|| assets.insert_texture(soft_dot())));
        self.dot
    }

    /// The length of this frame of a preview, which runs on its own clock.
    fn preview_time(&mut self, engine: &Engine, dt: f32) -> Option<f32> {
        let previous = self.previewed.take();
        if dt > 0.0 || !engine.contains_resource::<ParticlePreview>() { return None; }
        let now = Instant::now();
        self.previewed = Some(now);
        Some(previous.map_or(0.0, |previous| (now - previous).as_secs_f32().min(0.1)))
    }
}

impl Plugin for ParticlesPlugin {
    fn name(&self) -> &'static str { "particles" }
    fn dependencies(&self) -> Vec<&'static str> { Vec::new() }
    /// After everything has moved and world transforms are up to date.
    fn update_stage(&self) -> Stage { Stage::RenderExtract }

    fn initialize(&mut self, engine: &mut Engine) -> Result<(), Box<dyn Error>> {
        if let Some(components) = engine.get_resource_mut::<ComponentManager>() {
            components.register_reflected::<ParticleEmitter>();
        }
        Ok(())
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) -> Result<(), Box<dyn Error>> {
        remove_leftovers(engine);
        let emitters = emitters_in_order(engine);
        if emitters.is_empty() { return Ok(()); }
        let mut listeners: HashMap<Entity, Vec<EmitterTrigger>> = HashMap::new();
        for emitter in &emitters {
            if let Some(parent) = emitter.parent { listeners.entry(parent).or_default().push(emitter.trigger); }
        }

        let preview = self.preview_time(engine, dt);
        let dot = self.dot(engine);
        let mut done = Vec::new();
        for emitter in &emitters {
            let events = match emitter.parent.and_then(|parent| engine.raw_world().get::<Particles>(parent)) {
                Some(parent) => parent.events(emitter.trigger).collect(),
                None => Vec::new(),
            };
            let listeners = listeners.get(&emitter.entity).map_or(&[][..], Vec::as_slice);
            let time = preview.unwrap_or(dt);
            if update_emitter(engine, emitter.entity, &events, listeners, dot, time, preview.is_some()) {
                done.push(emitter.entity);
            }
        }
        for entity in done {
            let Some(actor) = engine.actor(entity) else { continue; };
            if is_over(engine, actor) { actor.despawn(engine); }
        }
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

struct EmitterEntry {
    entity: Entity,
    trigger: EmitterTrigger,
    /// Whose particles trigger it.
    parent: Option<Entity>,
    /// Number of entities above it.
    depth: usize,
}

/// All emitters, those that trigger others before them.
fn emitters_in_order(engine: &Engine) -> Vec<EmitterEntry> {
    let mut emitters: Vec<EmitterEntry> = engine
        .raw_world()
        .query::<ParticleEmitter>()
        .into_iter()
        .map(|(entity, emitter)| {
            let above = |actor: &Actor| actor.parent(engine);
            let parents = std::iter::successors(engine.actor(entity).as_ref().and_then(above), above);
            let timed = emitter.trigger == EmitterTrigger::Timed;
            EmitterEntry {
                entity,
                trigger: emitter.trigger,
                parent: parents.clone().next().filter(|_| !timed).map(|parent| parent.entity()),
                depth: if timed { 0 } else { parents.count() },
            }
        })
        .collect();
    emitters.sort_by_key(|emitter| emitter.depth);
    emitters
}

/// Advances and draws one emitter. Returns whether its entity wants to be gone
/// once the effect is over.
fn update_emitter(
    engine: &mut Engine,
    entity: Entity,
    events: &[Event],
    listeners: &[EmitterTrigger],
    dot: Option<TextureHandle>,
    dt: f32,
    preview: bool,
) -> bool {
    let world = engine.raw_world();
    let place = world
        .get::<GlobalTransform>(entity)
        .cloned()
        .or_else(|| world.get::<Transform>(entity).map(GlobalTransform::from))
        .unwrap_or_default();
    let Some(mut emitter) = world.get::<ParticleEmitter>(entity).cloned() else { return false; };

    // Both are taken out while they are worked on.
    let world = engine.raw_world_mut();
    let mut particles = world.remove::<Particles>(entity).unwrap_or_else(|| Particles::new(entity.0));
    let mut batch = world.remove::<ParticleBatch>(entity).unwrap_or_default();

    let was_emitting = emitter.emitting;
    if preview { particles.repeat(&mut emitter, dt, PREVIEW_REST); }
    let obstacles = obstacles(engine, entity);
    let around = Surroundings { place, obstacles: obstacles.as_deref(), events, listeners };
    let changed = particles.advance(&mut emitter, &around, dt);
    let place = around.place;
    drop(obstacles);

    let form = match emitter.form {
        ParticleForm::Mesh => BatchForm::Meshes,
        ParticleForm::Sprite if emitter.trail > 0.0 => BatchForm::Trails,
        ParticleForm::Sprite => BatchForm::Sprites,
    };
    // Local particles follow their entity even while time stands still.
    if changed || emitter.local_space || batch.form != form {
        let (drawn, trails) = batch.edit();
        particles.draw(&emitter, &place, drawn, trails);
    }
    batch.form = form;
    batch.sheet = [emitter.sheet_columns, emitter.sheet_rows];
    batch.soft_edges = emitter.soft_edges;
    batch.ray_traced = emitter.ray_traced;
    batch.fallback_texture = dot;

    let world = engine.raw_world_mut();
    if was_emitting != emitter.emitting && !preview {
        if let Some(stored) = world.get_mut::<ParticleEmitter>(entity) { stored.emitting = emitter.emitting; }
    }
    world.insert(entity, particles);
    world.insert(entity, batch);
    emitter.despawn_when_done && emitter.trigger == EmitterTrigger::Timed && dt > 0.0 && !preview
}

/// Whether the effects of an entity and everything below it have ended.
fn is_over(engine: &Engine, actor: Actor) -> bool {
    let world = engine.raw_world();
    let own = world.get::<ParticleEmitter>(actor.entity()).zip(world.get::<Particles>(actor.entity()));
    own.is_none_or(|(emitter, particles)| particles.is_done(emitter))
        && actor.children(engine).into_iter().all(|child| is_over(engine, child))
}

/// Finds what particles collide with, apart from their own entity.
#[cfg(feature = "physics")]
fn obstacles(engine: &Engine, entity: Entity) -> Option<Box<Obstacles<'_>>> {
    let physics = engine.get_resource::<vetrace_physics::PhysicsState>()?;
    Some(Box::new(move |from, way| {
        let hit = physics.first_surface(from, way, Some(entity))?;
        Some(crate::simulation::Hit { point: hit.position, normal: hit.normal })
    }))
}

#[cfg(not(feature = "physics"))]
fn obstacles(_: &Engine, _: Entity) -> Option<Box<Obstacles<'_>>> { None }

/// An entity whose emitter was removed loses its particles too.
fn remove_leftovers(engine: &mut Engine) {
    let world = engine.raw_world_mut();
    let leftovers: Vec<Entity> =
        world.query::<Particles>().into_iter().map(|(entity, _)| entity).filter(|entity| !world.has::<ParticleEmitter>(*entity)).collect();
    for entity in leftovers {
        world.remove::<Particles>(entity);
        world.remove::<ParticleBatch>(entity);
    }
}

fn soft_dot() -> TextureAsset {
    const SIZE: u32 = 64;
    let rgba8 = (0..SIZE * SIZE)
        .flat_map(|i| {
            let center = |v: u32| (v as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let distance = center(i % SIZE).powi(2) + center(i / SIZE).powi(2);
            let alpha = (1.0 - distance).max(0.0).powi(2);
            [255, 255, 255, (alpha * 255.0 + 0.5) as u8]
        })
        .collect();
    TextureAsset { name: "particles: soft dot".into(), width: SIZE, height: SIZE, rgba8, ..TextureAsset::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use crate::{Curve, EmitterShape, ParticleBundle};
    use vetrace_core::reflection::{DynamicValue, FieldKind, VetraceComponent};

    fn engine() -> (Engine, ParticlesPlugin) {
        let (mut engine, mut plugin) = (Engine::new(), ParticlesPlugin::new());
        engine.insert_resource(RenderAssets::default());
        plugin.initialize(&mut engine).unwrap();
        (engine, plugin)
    }

    fn count(engine: &Engine, actor: Actor) -> usize {
        actor.get_component::<Particles>(engine).map_or(0, Particles::count)
    }

    #[test]
    fn an_emitter_hands_its_particles_to_the_renderer_until_it_is_removed() {
        let (mut engine, mut plugin) = engine();
        let actor = engine.spawn_actor("smoke").with(Transform::default()).bundle(ParticleBundle::smoke()).build();
        for _ in 0..30 { plugin.update(&mut engine, 1.0 / 30.0).unwrap(); }
        assert!(count(&engine, actor) > 10);
        let batch = actor.get_component::<ParticleBatch>(&engine).unwrap();
        assert_eq!(batch.particles().iter().filter(|particle| particle.is_visible()).count(), count(&engine, actor));
        assert!(batch.fallback_texture.is_some());

        engine.raw_world_mut().remove::<ParticleEmitter>(actor.entity());
        plugin.update(&mut engine, 1.0 / 30.0).unwrap();
        assert!(actor.get_component::<ParticleBatch>(&engine).is_none());
    }

    #[test]
    fn a_paused_game_freezes_its_particles() {
        let (mut engine, mut plugin) = engine();
        let actor = engine.spawn_actor("fire").with(Transform::default()).bundle(ParticleBundle::fire()).build();
        for _ in 0..10 { plugin.update(&mut engine, 1.0 / 30.0).unwrap(); }
        let before = actor.get_component::<ParticleBatch>(&engine).unwrap().particles().to_vec();
        for _ in 0..10 { plugin.update(&mut engine, 0.0).unwrap(); }
        assert_eq!(actor.get_component::<ParticleBatch>(&engine).unwrap().particles(), before);
    }

    #[test]
    fn finished_effects_remove_their_entity_but_waiting_ones_stay() {
        let (mut engine, mut plugin) = engine();
        let explosion = engine.spawn_actor("explosion").with(Transform::default()).bundle(ParticleBundle::explosion()).build();
        let mut bundle = ParticleBundle::explosion();
        bundle.emitter.emitting = false;
        let waiting = engine.spawn_actor("mine").with(Transform::default()).bundle(bundle).build();
        plugin.update(&mut engine, 1.0 / 30.0).unwrap();
        assert!(count(&engine, explosion) > 50);
        for _ in 0..60 { plugin.update(&mut engine, 1.0 / 30.0).unwrap(); }
        assert!(engine.actor(explosion.entity()).is_none());
        assert!(engine.actor(waiting.entity()).is_some());
    }

    #[test]
    fn studio_and_lua_see_every_setting() {
        let (engine, _) = engine();
        let components = engine.get_resource::<ComponentManager>().unwrap();
        let schema = components.descriptor(ParticleEmitter::STABLE_ID).unwrap().schema.as_ref().unwrap();
        let shape = schema.fields.iter().find(|field| field.name == "shape").unwrap();
        assert_eq!(shape.kind, FieldKind::Enum);
        assert_eq!(shape.enum_variants, ["Point", "Sphere", "SphereSurface", "Box", "Disc", "Ring"]);
        let DynamicValue::Object(settings) = DynamicValue::from_serialize(&ParticleEmitter::default()).unwrap() else { panic!() };
        assert_eq!(schema.fields.len(), settings.len());
        assert!(schema.fields.iter().all(|field| field.group.is_some()));
        let size = schema.fields.iter().find(|field| field.name == "size_over_life").unwrap();
        assert_eq!(size.kind, FieldKind::Curve);
        assert_eq!(size.description.as_deref(), Some("Multiplies the size over a particle's life."));
        // A scene only has to name what it changes.
        let emitter: ParticleEmitter = serde_json::from_str(r#"{"rate":5.0,"shape":"Disc","size_over_life":[[0,1],[1,0]]}"#).unwrap();
        let size_over_life = Curve::new([[0.0, 1.0], [1.0, 0.0]]);
        assert_eq!(emitter, ParticleEmitter { rate: 5.0, shape: EmitterShape::Disc, size_over_life, ..ParticleEmitter::default() });
    }

    #[test]
    fn a_firework_waits_for_its_last_star() {
        let (mut engine, mut plugin) = engine();
        // The child comes first, so that only the hierarchy puts them in order.
        let stars = ParticleEmitter {
            trigger: EmitterTrigger::ParentDeath, burst: 20, min_lifetime: 0.5, max_lifetime: 0.5, ..ParticleEmitter::default()
        };
        let stars = engine.spawn_actor("stars").with(Transform::default()).with(stars).build();
        let rocket = ParticleEmitter {
            rate: 0.0, burst: 2, min_lifetime: 0.3, max_lifetime: 0.3, despawn_when_done: true, ..ParticleEmitter::default()
        };
        let rocket = engine.spawn_actor("rocket").with(Transform::default()).with(rocket).build();
        stars.set_parent(&mut engine, rocket).unwrap();
        for frame in 0..60 {
            plugin.update(&mut engine, 1.0 / 60.0).unwrap();
            match frame {
                10 => assert_eq!((count(&engine, rocket), count(&engine, stars)), (2, 0)),
                25 => assert_eq!((count(&engine, rocket), count(&engine, stars)), (0, 40)),
                _ => {}
            }
        }
        assert!(engine.actor(rocket.entity()).is_none() && engine.actor(stars.entity()).is_none());
    }

    #[test]
    fn a_preview_runs_while_paused_and_changes_nothing() {
        let (mut engine, mut plugin) = engine();
        engine.insert_resource(ParticlePreview);
        let actor = engine.spawn_actor("explosion").with(Transform::default()).bundle(ParticleBundle::explosion()).build();
        let before = actor.get_component::<ParticleEmitter>(&engine).unwrap().clone();
        for _ in 0..12 {
            plugin.update(&mut engine, 0.0).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(count(&engine, actor) > 50);
        assert_eq!(*actor.get_component::<ParticleEmitter>(&engine).unwrap(), before);
    }

    #[cfg(feature = "physics")]
    #[test]
    fn particles_land_on_colliders_even_in_a_paused_editor() {
        use vetrace_physics::{Collider, RapierPhysicsPlugin, StaticBody};
        let (mut engine, mut plugin) = engine();
        let mut physics = RapierPhysicsPlugin::new();
        physics.initialize(&mut engine).unwrap();
        let block = |sensor, y: f32| {
            let collider = Collider { half_extents: Vec3::new(5.0, 0.5, 5.0), sensor, ..Collider::default() };
            (Transform { translation: Vec3::Y * y, ..Transform::default() }, collider)
        };
        for (place, collider) in [block(false, 0.0), block(true, 2.0)] {
            engine.spawn_actor("block").with(place).with(StaticBody::default()).with(collider).build();
        }
        let snow = ParticleEmitter {
            rate: 0.0, burst: 50, direction: Vec3::NEG_Y, min_speed: 4.0, max_speed: 6.0, collision: crate::ParticleCollision::Stick, ..ParticleEmitter::default()
        };
        // It starts inside a collider of its own.
        let (place, own) = block(false, 4.0);
        let snow = engine.spawn_actor("snow").with(place).with(StaticBody::default()).with(own).with(snow).build();
        engine.sync_transforms();
        physics.update(&mut engine, 0.0).unwrap();
        for _ in 0..60 { plugin.update(&mut engine, 1.0 / 60.0).unwrap(); }
        let batch = snow.get_component::<ParticleBatch>(&engine).unwrap();
        let heights: Vec<f32> = batch.particles().iter().map(|particle| particle.position.y).collect();
        assert_eq!(heights.len(), 50);
        assert!(heights.iter().all(|height| (0.5..0.6).contains(height)), "{heights:?}");
    }
}
