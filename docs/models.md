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

## Things to know

- Lights in a model file are left out. Add them in Studio.
- Things can pass through a model, except for the parts that its file names as colliders,
  such as `COL_wall`. For the others, add a Collider component or invisible boxes.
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
    .with(Model { path: "assets/models/chair.glb".into() })
    .build();
```
