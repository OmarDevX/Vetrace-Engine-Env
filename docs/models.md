# Models in Studio

Studio places `.glb`, `.gltf` and `.obj` files in a scene:

- Drag one from **Assets** into the 3D view. It stands where you drop it.
- **Add → Model…** picks a file from anywhere, copies it into `assets/models/` and
  places it in the middle of the view.
- **Import Files…** in Assets only copies files into the project. Double-click a model
  there to place it.

A `.gltf` or `.obj` often keeps its pictures and data in files next to it. Importing
brings those along, into a folder of the model's own.

A placed model is one object, to move, turn, scale, copy into other scenes or delete.
Its **Model** component holds the path, and scenes save nothing else, so many copies of a
large model stay cheap. Studio shows a file again when it changes, for example after
another export from Blender.

| | `.glb`, `.gltf` | `.obj` |
| --- | --- | --- |
| Color, picture, normal map, glow, transparency | yes | yes |
| Metal and roughness | yes | numbers only (`Pm`, `Pr`) |
| Glass (transmission) | yes | no |
| Animation, skeletons | yes | no |

Other formats, such as `.fbx` and `.blend`, can be exported from Blender as `.glb`.

## Collision

**Collision** in the Model component says what things bump into:

| | |
| --- | --- |
| **Exact** | Its triangles. For levels, houses and other things that stay in place. |
| **Convex** | Its outline, as if wrapped tightly. For props that move, such as barrels. |
| **Box** | A box around each part. The cheapest. |
| **None** | Nothing. |

Models that you place start with Exact, and characters with None. Characters need a
**Character Body 3D** component instead, which is a capsule. Models in scenes from before
this choice existed keep None.

A model stays in place unless it has a **Rigid Body 3D** component, which lets it fall
and be pushed. That uses Convex even if you choose Exact. Copies share their shape, so
many of them stay cheap.

A file can also name its own colliders, such as `COL_wall`. Then only those count.

Collision needs **Physics** under **Project → Features**, and works in Play, not while
you edit. Shapes from **Add**, such as cubes, are not solid until they have a **Collider**
component.

### Walking through a level

1. Add a capsule, move it above the floor of your level, and set the Size in its
   **Shape** to 0.9, 1.8, 0.9.
2. Give it a **Character Body 3D** component, and a **Lua Script** with this script.
3. Turn on **Grab cursor while playing** under **Project**, and press Play. Alt+F4
   closes the game.

```lua
-- Walk with WASD, look around with the mouse, jump with Space.
return {
    properties = {
        speed = { type = "number", default = 4.0 },
    },

    ready = function(self)
        self.turn, self.tilt = 0.0, 0.3
    end,

    update = function(self)
        local dx, dy = Input.mouse_delta()
        self.turn = self.turn - dx * 0.003
        self.tilt = math.max(-0.2, math.min(self.tilt + dy * 0.003, 1.2))
        local sin, cos = math.sin(self.turn), math.cos(self.turn)

        local ahead, side = 0.0, 0.0
        if Input.key_down("W") then ahead = ahead + 1.0 end
        if Input.key_down("S") then ahead = ahead - 1.0 end
        if Input.key_down("D") then side = side + 1.0 end
        if Input.key_down("A") then side = side - 1.0 end
        local speed = self.speed / math.max(1.0, math.sqrt(ahead * ahead + side * side))

        local body = self.components.CharacterBody3D
        body.desired_velocity.x = (side * cos - ahead * sin) * speed
        body.desired_velocity.z = (-side * sin - ahead * cos) * speed
        if Input.key_pressed("Space") then body.jump_requested = true end

        local at = self.components.Transform.translation
        local back, up = 5.0 * math.cos(self.tilt), 5.0 * math.sin(self.tilt)
        Camera.set_position(at.x + sin * back, at.y + 0.5 + up, at.z + cos * back)
        Camera.set_target(at.x, at.y + 0.5, at.z)
    end,
}
```

## Things to know

- Lights in a model file are left out. Add them in Studio.
- Pictures from 1024 pixels are compressed (BC7) while loading, to a quarter of the
  memory. A 4K picture takes about 22 MB of graphics memory, so 100 of them need 2.2 GB.
  Their sides have to be multiples of 4 for that, which most are.
- Studio shows a character in its first pose. Animation has to be on under **Project →
  Features** for it to move in the game, where the first clip plays by itself.

## Lua

The object with the `Model` component is what `Model.play` expects:

```lua
return {
    ready = function(self)
        Model.play(self.entity, "Walk")
    end,
}
```

## Rust

`vetrace_render::Model` works on any actor, with the `gltf_loader` feature. Its path
starts from the `AssetRoot` resource, which `vetrace_runtime` sets to the project:

```rust
engine
    .spawn_actor("chair")
    .with(Transform::default())
    .with(Model { path: "assets/models/chair.glb".into(), collision: ModelCollision::Exact })
    .build();
```
