use std::any::Any;
use std::error::Error;

use vetrace_core::{ComponentManager, Engine, Entity, GlobalTransform, Plugin, Stage, Transform};
use vetrace_render::{RenderAssets, SpriteBatch3D, TextureAsset, TextureHandle};

use crate::{EmitterShape, ParticleEmitter, Particles};

const EMITTER: &str = "vetrace.particles.emitter";

/// Simulates every [`ParticleEmitter`] and hands the result to the renderer.
#[derive(Default)]
pub struct ParticlesPlugin {
    /// The soft round picture for emitters whose material has no texture.
    dot: Option<TextureHandle>,
}

impl ParticlesPlugin {
    pub fn new() -> Self { Self::default() }

    fn dot(&mut self, engine: &mut Engine) -> Option<TextureHandle> {
        let assets = engine.get_resource_mut::<RenderAssets>()?;
        let kept = self.dot.filter(|dot| assets.textures.contains_key(&dot.0));
        self.dot = Some(kept.unwrap_or_else(|| assets.insert_texture(soft_dot())));
        self.dot
    }
}

impl Plugin for ParticlesPlugin {
    fn name(&self) -> &'static str { "particles" }
    fn dependencies(&self) -> Vec<&'static str> { Vec::new() }
    /// After everything has moved and world transforms are up to date.
    fn update_stage(&self) -> Stage { Stage::RenderExtract }

    fn initialize(&mut self, engine: &mut Engine) -> Result<(), Box<dyn Error>> {
        if let Some(components) = engine.get_resource_mut::<ComponentManager>() {
            components.register_reflected_named::<ParticleEmitter>(EMITTER, "Particle Emitter", "Rendering");
            components.register_enum_field::<EmitterShape>(EMITTER, "shape")?;
        }
        Ok(())
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) -> Result<(), Box<dyn Error>> {
        let emitters: Vec<Entity> = engine.raw_world().query::<ParticleEmitter>().into_iter().map(|(entity, _)| entity).collect();
        remove_leftovers(engine);
        if emitters.is_empty() { return Ok(()); }
        let dot = self.dot(engine);
        for entity in emitters { update_emitter(engine, entity, dot, dt); }
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

fn update_emitter(engine: &mut Engine, entity: Entity, dot: Option<TextureHandle>, dt: f32) {
    let world = engine.raw_world();
    let place = world
        .get::<GlobalTransform>(entity)
        .cloned()
        .or_else(|| world.get::<Transform>(entity).map(GlobalTransform::from))
        .unwrap_or_default();
    let Some(mut emitter) = world.get::<ParticleEmitter>(entity).cloned() else { return; };

    // Both are taken out while they are worked on.
    let world = engine.raw_world_mut();
    let mut particles = world.remove::<Particles>(entity).unwrap_or_else(|| Particles::new(entity.0));
    let mut batch = world.remove::<SpriteBatch3D>(entity).unwrap_or_default();

    let was_emitting = emitter.emitting;
    let changed = particles.advance(&mut emitter, &place, dt);
    // Local particles follow their entity even while time stands still.
    if changed || emitter.local_space { particles.draw(&emitter, &place, batch.sprites_mut()); }
    if batch.fallback_texture != dot { batch.fallback_texture = dot; }

    let done = emitter.despawn_when_done && dt > 0.0 && particles.is_done(&emitter);
    if was_emitting != emitter.emitting {
        if let Some(stored) = world.get_mut::<ParticleEmitter>(entity) { stored.emitting = emitter.emitting; }
    }
    world.insert(entity, particles);
    world.insert(entity, batch);
    if done {
        if let Some(actor) = engine.actor(entity) { actor.despawn(engine); }
    }
}

/// An entity whose emitter was removed loses its particles too.
fn remove_leftovers(engine: &mut Engine) {
    let world = engine.raw_world_mut();
    let leftovers: Vec<Entity> =
        world.query::<Particles>().into_iter().map(|(entity, _)| entity).filter(|entity| !world.has::<ParticleEmitter>(*entity)).collect();
    for entity in leftovers {
        world.remove::<Particles>(entity);
        world.remove::<SpriteBatch3D>(entity);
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
    TextureAsset { name: "particles: soft dot".into(), width: SIZE, height: SIZE, rgba8, revision: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParticleBundle;
    use vetrace_core::{Actor, DynamicValue, FieldKind};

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
        let batch = actor.get_component::<SpriteBatch3D>(&engine).unwrap();
        assert_eq!(batch.sprites().iter().filter(|sprite| sprite.is_visible()).count(), count(&engine, actor));
        assert!(batch.fallback_texture.is_some());

        engine.raw_world_mut().remove::<ParticleEmitter>(actor.entity());
        plugin.update(&mut engine, 1.0 / 30.0).unwrap();
        assert!(actor.get_component::<SpriteBatch3D>(&engine).is_none());
    }

    #[test]
    fn a_paused_game_freezes_its_particles() {
        let (mut engine, mut plugin) = engine();
        let actor = engine.spawn_actor("fire").with(Transform::default()).bundle(ParticleBundle::fire()).build();
        for _ in 0..10 { plugin.update(&mut engine, 1.0 / 30.0).unwrap(); }
        let before = actor.get_component::<SpriteBatch3D>(&engine).unwrap().sprites().to_vec();
        for _ in 0..10 { plugin.update(&mut engine, 0.0).unwrap(); }
        assert_eq!(actor.get_component::<SpriteBatch3D>(&engine).unwrap().sprites(), before);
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
        let schema = components.descriptor(EMITTER).unwrap().schema.as_ref().unwrap();
        let shape = schema.fields.iter().find(|field| field.name == "shape").unwrap();
        assert_eq!(shape.kind, FieldKind::Enum);
        assert_eq!(shape.enum_variants, ["Point", "Sphere", "Box", "Disc"]);
        let DynamicValue::Object(settings) = DynamicValue::from_serialize(&ParticleEmitter::default()).unwrap() else { panic!() };
        assert_eq!(schema.fields.len(), settings.len());
        // A scene only has to name what it changes.
        let emitter: ParticleEmitter = serde_json::from_str(r#"{"rate":5.0,"shape":"Disc"}"#).unwrap();
        assert_eq!(emitter, ParticleEmitter { rate: 5.0, shape: EmitterShape::Disc, ..ParticleEmitter::default() });
    }
}
