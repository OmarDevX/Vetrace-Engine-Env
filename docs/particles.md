# Particles

`vetrace_particles` adds fire, smoke, sparks, explosions, weather and similar
effects. Its particles are drawn by the normal renderer and by the path tracer.
Studio and the player include the plugin. A Rust game adds it after the renderer:

```rust
AppBuilder::new()
    .add_plugin(RenderPlugin::new())
    .add_plugin(ParticlesPlugin::new());
```

## Ready-made effects

```rust
engine.spawn_actor("campfire").with(Transform::default()).bundle(ParticleBundle::fire()).build();
```

`fire`, `smoke`, `sparks`, `explosion`, `rain`, `snow`, `confetti` and `magic` are
bundles of an emitter, a material and, for the ones that glow, a light. Change any
part before adding it, and scale the entity to scale the effect:

```rust
let mut torch = ParticleBundle::fire();
torch.emitter.rate = 60.0;
engine
    .spawn_actor("torch")
    .with(Transform { scale: Vec3::splat(0.4), ..Transform::default() })
    .bundle(torch)
    .build();
```

`explosion` removes its entity when it is over. To see what effects can do, run
`cargo run --release -p vetrace_raytracing --example particles`.

## In Studio

**Add → Particles** adds a ready-made effect. **Add component → Particle Emitter**
puts one on an entity, and **Use a preset** in the emitter's settings replaces them
with those of a ready-made one.

Effects play while you edit, and the ones that end are repeated. Click an empty
place in a curve or gradient to add a point, drag points to move them, and
right-click one to remove it. Hover over a setting to see what it does.

## Your own effects

Add a `ParticleEmitter` and a `Material` to an entity.

| Emission | |
| --- | --- |
| `emitting` | Whether new particles appear. Turn it on again to repeat an effect |
| `trigger` | What makes them appear, see [Effects that trigger others](#effects-that-trigger-others) |
| `rate`, `burst` | Particles per second, and at once when it starts |
| `duration` | Seconds until it stops by itself; 0 keeps going |
| `prewarm` | Starts as if it had been running for so many seconds |
| `time_scale` | Speed of the whole effect |
| `max_particles` | Most particles alive at once |
| `despawn_when_done` | Remove the entity after its last particle |

| Shape | |
| --- | --- |
| `shape`, `shape_size` | Where they appear: `Point`, `Sphere`, `SphereSurface`, `Box`, `Disc` or `Ring` |
| `direction`, `spread` | Where they fly, and the largest angle from it in degrees |

| Movement and forces | |
| --- | --- |
| `min_lifetime`, `max_lifetime` | Seconds |
| `min_speed`, `max_speed` | Units per second |
| `inherit_velocity` | Share of the emitter's velocity they start with |
| `local_space` | Particles move along with the entity |
| `gravity`, `drag` | Acceleration and slowing down |
| `radial_force`, `orbit_force` | Acceleration away from the entity, and around it |
| `turbulence`, `turbulence_size` | Strength and size of swirls in the air |

| Collision | |
| --- | --- |
| `collision` | What happens at physics colliders: `Ignore`, `Bounce`, `Stick` or `Die` |
| `bounce`, `friction` | Share of the speed that is kept, and how much sliding slows them |

| Look | |
| --- | --- |
| `form` | `Sprite`, or `Mesh` for copies of the entity's own mesh or shape |
| `size`, `size_variation` | Width, and how much it differs between particles |
| `size_over_life` | A curve of `[time, value]` points that multiplies the size |
| `start_color` | A gradient of `[time, red, green, blue, alpha]` stops that each particle picks one color from |
| `color_over_life` | A gradient that multiplies that color, and fades particles in and out |
| `stretch` | Draws streaks, as long as the way a particle goes in this many seconds |
| `trail` | Draws ribbons along the way it took in this many seconds |
| `soft_edges` | Distance over which sprites fade before they cut into walls and floors |
| `ray_traced` | Whether rays hit the particles, see [Speed](#speed) |
| `start_angle`, `spin` | Largest angle at the start, and fastest turn per second, in degrees |
| `sheet_columns`, `sheet_rows` | Pictures in the texture |
| `sheet_cycles`, `sheet_random_start` | How often all of them are played in a life, and whether to begin at any of them |

Time in curves and gradients goes from 0, when a particle appears, to 1, when it
disappears.

The entity's `Material` does the rest:

- **`base_color_texture`** is the picture. Without one, particles are soft dots.
- **`emissive`** makes them glow. The particle's color tints it, so white works for
  most effects. Set `base_color` to black for flames, which reflect no light.
- **`alpha_mode`**: `Additive` only ever brightens what is behind, for magic and
  lasers. `Mask` gives hard edges, for leaves or paper. Anything else blends softly.
  Meshes keep the mode they have.

The path tracer lights the scene with glowing particles. The normal renderer needs
an `EmissiveLightEmitter` on the same entity for that; its brightness follows the
particles. The path tracer ignores it, so the scene is not lit twice.

A `CustomShaderMaterial` on the entity draws the particles with your own shader. With
the `Full` vertex interface, `color` holds the particle's color and `lightmap_uv`
holds how much of its life is over and a random number of its own, both from 0 to 1.
Use the `Transparent` bucket and no depth writes for see-through ones.

## Effects that trigger others

An emitter on a child entity can react to the particles of its parent's emitter:

| `trigger` | Releases |
| --- | --- |
| `Timed` | `rate` per second and `burst` at the start, as usual |
| `ParentBirth`, `ParentDeath` | `burst` wherever a parent's particle appears or disappears |
| `ParentCollision` | `burst` wherever one hits something, away from the surface |
| `ParentFlight` | `rate` per second along the way of each of them |

With `inherit_velocity` they take on the speed of the particle that triggered them.
Children can have children: in the example's fireworks, a rocket leaves sparks,
bursts into stars, and every star crackles as it goes out.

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
            collision = "Bounce", size = 0.035, stretch = 0.035,
            size_over_life = {{0, 1}, {1, 0.4}},
            start_color = {{0, 1, 0.36, 0.08, 1}},
            color_over_life = {{0, 1, 1, 1, 1}, {0.6, 1, 0.6, 0.5, 1}, {1, 1, 0.4, 0.2, 0}},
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

All particles of an emitter are one object with one draw call. The CPU simulates them,
on all cores if there are many, and the graphics card builds the sprites. 10,000
sprites take less than a millisecond of CPU time on two cores, and 100,000 take five to
ten. A few emitters with thousands of particles are cheaper than thousands of emitters.

Trails, meshes, custom shaders and `Mask` materials need real triangles for every
particle, which costs several times as much. So does path tracing, where every ray that
crosses a cloud of particles also has to look at those in its way. Turn `ray_traced`
off for effects with many particles that give no light, as `rain` and `snow` do. They
are then drawn over the traced picture, without shadows and mirror images.

Collision costs a ray per particle and step, and a mesh costs as much as it has
vertices, for every copy. Large smoke puffs that overlap cost the graphics card more
than their number suggests. `--many 50000` adds that many particles to the example,
to try it on your computer, and `--profile` prints where the time goes if you build
with `--features profiler`.

## Limits

- Collision needs the physics plugin, and only sees colliders, not what is drawn.
- Sprites and trails face the main camera, also in mirrors and in render textures.
- In the path tracer's `Reference` mode, `soft_edges` has no effect and `Additive`
  blends.
- The SDL and web renderers don't show particles.
