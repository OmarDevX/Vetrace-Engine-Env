# Exposure, colours and glow

A **Post Processing** component says how the finished picture of a scene looks, in the
normal renderer and with [ray tracing](ray-tracing.md). In Studio, choose **Add → Post
Processing**. New projects and new 3D scenes have one already. Where it is doesn't
matter, and one is enough.

## Exposure

Sunlight is a hundred times brighter than the shade of a hall, more than a screen can
show. Cameras and eyes adapt to where they look, and **Auto Exposure** does that here.
So rather than making the sun stronger until a dark hall can be seen, leave it at
around 4 and turn this on.

| | |
| --- | --- |
| `auto_exposure` | Adapt to how bright the scene is. Sunny scenes stay about as they are |
| `exposure` | Brightens or darkens the picture. With auto exposure, on top of it |
| `max_exposure` | The most that dark scenes are brightened. Lower it for nights and horror |
| `min_exposure` | The most that bright scenes are darkened |
| `adaptation_speed` | How quickly it adapts. The first look at a scene is right at once |

Interfaces and 2D sprites keep their colours.

Auto exposure can't add light. Shade that is black without it needs some: from the sky
(**Add → Light → Sun and Sky**), lamps, or ray tracing, where light bounces.

## Colours and glow

| | |
| --- | --- |
| `tone_mapper` | How bright light becomes screen colours: `Aces` has contrast like film, `Neutral` and `Reinhard` are softer, `Off` cuts off what is too bright |
| `gamma` | 2.2 leaves the picture as it is |
| `temperature` | From cold and blue (-1) to warm and orange (1). 0 leaves the picture as it is, for `tint` too |
| `tint` | From green (-1) to magenta (1) |
| `saturation` | How strong colours are: 0 is black and white, 1 leaves them as they are, 2 is the most |
| `contrast` | How far bright and dark are apart, from 0.5 to 2. 1 leaves them as they are |
| `bloom` | Glow around bright things: `enabled`, how bright they must be (`threshold`, where 1 is about as bright as white paper in the light), how strong (`intensity`) and how wide (`radius`) |

## The order of things

The scene is drawn as light, which can be any amount brighter than white. Reflections
(`ssr`), ink outlines, depth of field, motion blur and bloom work on that, in this order.
Then temperature, tint, contrast and saturation change it, and the tone mapper turns it
into the colours of the screen, once and for everything. A game's own `CustomPostProcessPass`es
come after that and see the same colours as the player, and FXAA is last.

The shader of a `CustomShaderMaterial` returns light too, and what it returns is tone
mapped with everything else. To get exactly the colour that you ask for, whatever the
exposure and the tone mapper are, use `screen_color`, which every such shader has. Only
temperature, tint, contrast and saturation still change it, as they do the whole picture:

```wgsl
return vec4<f32>(screen_color(vec3<f32>(1.0, 0.5, 0.1)), 1.0);
```

## Depth of field

A camera's lens is only sharp at one distance. **Depth Of Field** blurs what is in front
of and behind it, the way a real lens does: small bright things become discs, and what is
near spreads over what is behind it.

| | |
| --- | --- |
| `enabled` | Off is sharp everywhere |
| `auto_focus` | Focus on what is in the middle of the picture, as cameras do. It sees everything that is drawn, except for see-through things and particles, and takes a moment. What is thin, such as a twig, has to fill a quarter of the very middle |
| `focus_distance` | How far in front of the camera things are sharp, without auto focus |
| `lens_width` | Width of the lens in meters. Wider blurs more. A real 50 mm f/1.4 lens has 0.036; games often want more, such as the 0.1 that it starts with |

It works in the normal renderer and with [ray tracing](ray-tracing.md). There, `reference`
mode looks through a real lens, which also gets mirrors and glass right: what they show is
blurred by how far away it is. Everywhere else, the finished picture is blurred just as
much, but mirrors and glass like the surface itself, and see-through things like what is
behind them. Discs are at most a tenth of the picture's height wide.

## Motion blur

**Motion Blur** draws streaks along the way that things go while the shutter of the camera
is open. They come from the camera's own motion and from that of every object, so a
character that the camera follows stays sharp while the world streaks past.

| | |
| --- | --- |
| `enabled` | Off is sharp however fast things are |
| `shutter_time` | How long the shutter is open, in seconds. Longer makes longer streaks. It starts at 0.01; films have about 0.02 |

It works in the normal renderer and with ray tracing. An object moves as a whole: the
swing of a character's arms, particles, and what moves in a mirror or behind glass leave no
streaks of their own. Streaks are at most a twentieth of the picture's height long, and a
jump of the camera to another place makes none. Games that don't run in the player have to
keep `RenderSettings::time_seconds`, as custom shaders need too.

## Lua

`Rendering.set` changes the component of the scene, if it has one:

```lua
Rendering.set("auto_exposure", true)
Rendering.set("max_exposure", 4)   -- it is night
Rendering.set("exposure", 1.5)
Rendering.set("saturation", 0)     -- a memory, in black and white
```

## Rust

`vetrace_render::PostProcessing` is a component and also a resource, for games without
one in their scene. `PostProcessing::change` changes the one in use:

```rust
PostProcessing::change(engine, |post| post.auto_exposure = true);
```
