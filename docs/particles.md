# Particles

`vetrace_particles` adds fire, smoke, sparks, explosions and similar effects. Its
particles are drawn by the normal renderer and by the path tracer. Studio and the
player include the plugin. A Rust game adds it after the renderer:

```rust
AppBuilder::new()
    .add_plugin(RenderPlugin::new())
    .add_plugin(ParticlesPlugin::new());
```

## Ready-made effects

```rust
engine.spawn_actor("campfire").with(Transform::default()).bundle(ParticleBundle::fire()).build();
```

`fire`, `smoke`, `sparks` and `explosion` are bundles of an emitter, a material and,
for the ones that glow, a light. Change any part before adding it, and scale the
entity to scale the effect:

```rust
let mut torch = ParticleBundle::fire();
torch.emitter.rate = 60.0;
engine
    .spawn_actor("torch")
    .with(Transform { scale: Vec3::splat(0.4), ..Transform::default() })
    .bundle(torch)
    .build();
```

`explosion` removes its entity when it is over. To see them all, run
`cargo run --release -p vetrace_raytracing --example particles`.

## Your own effects

Add a `ParticleEmitter` and a `Material` to an entity. In Studio, choose
**Add Component → Particle Emitter**; particles move while the game plays.

| Setting | Meaning |
| --- | --- |
| `emitting` | Whether new particles appear. Turn it on again to repeat an effect |
| `rate`, `burst` | Particles per second, and at once when it starts |
| `duration` | Seconds until it stops by itself; 0 keeps going |
| `max_particles` | Most particles alive at once |
| `despawn_when_done` | Remove the entity after its last particle |
| `shape`, `shape_size` | Where they appear: `Point`, `Sphere`, `Box` or `Disc` |
| `direction`, `spread` | Where they fly, and the largest angle from it in degrees |
| `min_speed`, `max_speed` | Units per second |
| `min_lifetime`, `max_lifetime` | Seconds |
| `gravity`, `drag`, `turbulence` | Acceleration, slowing down, and swirling air |
| `local_space` | Particles move along with the entity |
| `start_size`, `end_size`, `size_variation` | Width over a particle's life, and how much it differs between them |
| `start_color`, `end_color` | Red, green, blue and alpha over its life, each from 0 to 1 |
| `fade_in`, `fade_out` | Share of its life it takes to appear and disappear |
| `spin` | Fastest turn in degrees per second |
| `stretch` | Draws streaks, as long as the way a particle goes in this many seconds |

The entity's `Material` does the rest:

- **`base_color_texture`** is the picture. Without one, particles are soft dots.
- **`emissive`** makes them glow. The particle's color tints it, so white works for
  most effects. Set `base_color` to black for flames, which reflect no light.
- **`alpha_mode`**: `Mask` gives hard edges, for leaves or debris. Anything else
  blends softly.

The path tracer lights the scene with glowing particles. The normal renderer needs
an `EmissiveLightEmitter` on the same entity for that; its brightness follows the
particles. The path tracer ignores it, so the scene is not lit twice.

## Lua

```lua
return {
    start = function(engine, entity)
        entity:add_component("vetrace.render.material",
            { base_color = {0, 0, 0}, emissive = {7, 7, 7}, roughness = 1 })
        entity:add_component("vetrace.particles.emitter", {
            emitting = false, rate = 0, burst = 60,
            spread = 55, min_speed = 2, max_speed = 6,
            min_lifetime = 0.4, max_lifetime = 1.1, gravity = {0, -9.8, 0},
            start_size = 0.035, end_size = 0.015, stretch = 0.035,
            start_color = {1, 0.36, 0.08, 1}, end_color = {1, 0.14, 0.02, 1},
        })
    end,
    update = function(engine, entity, input, dt)
        if input:was_key_pressed("E") then
            entity:get_component("vetrace.particles.emitter").emitting = true
        end
    end,
}
```

## Speed

All particles of an emitter are one object with one draw call. Simulating and
preparing 10,000 of them takes one to two milliseconds of CPU time. A few emitters
with thousands of particles are cheaper than thousands of emitters. Large smoke
puffs that overlap cost the graphics card more than their number suggests.

## Limits

- Particles don't collide with anything, and cut into walls and floors they touch.
- They face the main camera, also in mirrors and in render textures.
- The SDL and web renderers don't show them.
