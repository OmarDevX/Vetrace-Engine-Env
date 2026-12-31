# Snow

The component **Snow** covers ground with snow that is really there: it has a surface that
things sink into and push away. Balls and boxes leave tracks, feet leave prints, and falling
snow fills them again. The normal renderer and [ray tracing](ray-tracing.md) both show it.

## Add it

1. Start with the ground: a model, a cube or a plane. Only what is seen from above counts, so
   snow can't lie on a bridge and below it at once.
2. Add an empty entity and make it a child of the ground.
3. Give it **Snow** and a **Material**, which is what the snow looks like. A base colour of
   0.93, 0.95, 0.98 and a roughness of 0.85 are good for fresh snow. With a normal map it looks
   grainy: `normal_texture_path` is where that is, and a picture covers one meter, unless
   `uv_scale` says otherwise.

| Snow | |
| --- | --- |
| `depth` | How deep it is, in meters |
| `drifts` | How uneven the wind has made it, from 0 to 1 |
| `max_slope` | Slopes that are steeper than this, in degrees, are bare |
| `lowest` | There is none on ground below this height, such as that of a river |
| `refill_minutes` | How long falling snow takes to fill what was pressed down. 0 keeps it forever |
| `seed` | Other numbers put the drifts elsewhere |

Snow doesn't hold anything up. Things stand on the ground below it, so a character stands in
snow as deep as it is. It doesn't slide down slopes either.

## Tracks and footprints

Bodies that move by physics press the snow by themselves. Characters don't, since nobody but
the game knows where their feet are. A script tells:

```lua
-- The sole of a shoe, turned as the player is, down through 80 % of the snow.
Snow.press({ x, 0, z }, { width = 0.11, length = 0.3, yaw = self.turn, depth = 0.8 })

-- How high the snow is at a place and how deep, or nil if it is bare.
local height, depth = Snow.surface({ x, 0, z })
```

`Snow.surface` is good for steps that sound right, and for slower walking in deep snow.
In Rust, those are `vetrace_snow::press` and `vetrace_snow::surface`.

## What it costs

Untouched snow has a point every 40 centimeters, and ground of more than 400 meters even
fewer. Only the pieces that something presses get one every 2.5 centimeters. There are up to
256 of those pieces, of 1.6 by 1.6 meters each. After that, the oldest tracks are smoothed
over. A thing that rolls through the snow takes less than a millisecond of each frame, and
snow that nothing touches takes no time apart from drawing it.
