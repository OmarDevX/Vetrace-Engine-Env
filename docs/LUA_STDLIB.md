# Lua standard library

Vetrace ships Lua modules for the plumbing most games need, so game scripts
can stay about game rules. They are compiled into the engine. Load them like
project modules:

```lua
local Timers  = Modules.require("vetrace/timers.lua")
local Check   = Modules.require("vetrace/check.lua")
local VMath   = Modules.require("vetrace/math.lua")
local Session = Modules.require("vetrace/net/session.lua")
local Link    = Modules.require("vetrace/net/link.lua")
```

Sources are in `vetrace_scripting_lua/lua/vetrace/`, with specs in
`vetrace_scripting_lua/lua/tests/` that run in `cargo test`.

## Rust and Lua parity

Games can be written in Rust or Lua, and neither side should be missing a
feature the other has. Each row below names the Rust API and the Lua API
that do the same job.

| Feature | Rust | Lua |
|---|---|---|
| Countdown, interval, cooldown | `vetrace_core::timers::{Countdown, Interval, Cooldown}` | `Timers.countdown/interval/cooldown` |
| Scheduled callbacks | `timers::Scheduler` (`after`, `every`, `cancel`, `pause`, `clear`, `update`) | `Timers.scheduler()` |
| Wall clock | `timers::unix_seconds()` | `Time.unix()` |
| Per-user files | `vetrace_core::storage::UserStorage` (engine resource) | `Storage.*` (uses the same resource) |
| Angle and value blending | `vetrace_net::lerp_angle`, `ComponentInterpolationState` | `VMath.lerp_angle`, `VMath.interpolation` |
| Join with compatibility check | `GameClientDriver` / `GameServerDriver` with `CompatibilityManifest` | `Session.join` / `Session.host` with `compat` |
| Room full / closed | `set_max_clients`, `set_accepting` → `Rejected(REJECT_FULL / REJECT_CLOSED)` | `max_seats`, `can_join` → problem `"full"` / `"closed"` |
| Heartbeat and timeouts | `Ping`/`Pong`, `set_heartbeat_interval`, `timeout()`, `timed_out_clients()` | automatic ping/pong, `timeout` option |
| Stale client rejoins | `Reset` packet → `ClientGameEvent::Reset` | `reset` packet, client rejoins |
| Per-player views | `flush_snapshot_with(\|client\| states)` | `project(state, seat)` |
| Events with state | `queue_event` + `flush_snapshot*` | `host.event` + `publish` → `on_event` |
| Input acknowledgement | `SnapshotFrame::ack_seq` | `client.acked` (compare with the number `client.send` returns) |
| Client → host messages | `send_message` → `ServerGameEvent::Message` | `client.send` → `validate_message` → `on_message` |
| Host → client messages | `send_message` / `broadcast_message` → `ClientGameEvent::Message` | `host.send` / `host.broadcast` → `on_message` |
| Reliable delivery | reliable RPCs (ack, resend, dedupe) | `{ reliable = true }` on any message |
| Leaving | `leave()` → `DisconnectRequested` | `client.leave()` → `on_leave` |

A few things exist on one side only, on purpose:

- **Rust only:** typed RPC registration and per-entity component
  replication. These rely on Rust types; in Lua, messages and requests are
  plain tables.
- **Lua only:** `vetrace/check.lua`, because Rust gets the same safety from
  typed serde decoding. Also request/reply with rate limiting, which Rust
  games build from RPCs, and the plain-Lua spec runner, which Rust covers
  with `cargo test`.

Headless authoring tools exist on both sides. Lua tools run with
`vetrace-tool`, and Rust tools call the same code directly:
`vetrace_scene` for scenes, `vetrace_scripting_lua::tool` for WAV and GLB.

## `vetrace/timers.lua`

Plain-data timers are ordinary tables, so they can sit inside saved or
networked state:

| Call | Does |
|---|---|
| `Timers.countdown(s)` | One-shot timer. `Timers.tick(t, dt)` returns `true` once, when it reaches zero. `done`, `reset(t[, s])`, `progress`, `display` (whole seconds, rounded up) and `scale(t, f)` |
| `Timers.interval(period[, first])` | Repeating. `Timers.due(i, dt[, max_catch_up])` returns how many times it fired this step (missed fires are dropped unless you allow catch-up). `trigger(i)` fires on the next update; `restart(i[, period])` starts a fresh period |
| `Timers.cooldown(s)` | Ready at the start. `Timers.use(c)` returns `true` and starts it if ready; advance with `tick` |

`Timers.scheduler()` runs callbacks: `s:after(delay, fn)`, `s:every(period, fn[, first])`,
`s:cancel(handle)` (or `handle:cancel()`), `s:pause(bool)`, `s:clear()`, and
`s:update(dt)` once a frame. A repeating callback runs at most once per
update and keeps to its original schedule after a long frame.

Bad `dt` values (negative, NaN, infinite) count as 0, and float noise never
leaves a timer stuck a hair above zero.

## `vetrace/check.lua`

Validation for untrusted input such as network messages and save files.
`finite`, `number(n, lo, hi)`, `integer(n, lo, hi)`, `text(s, min, max[, charset])`,
`id(s[, max])` (`[a-z][a-z0-9_]*`), `one_of(v, set)` and `list(t[, max])`.
Each returns a boolean and never errors.

## `vetrace/net/session.lua`

A host-authoritative lobby that works over any transport: you pass
`send(addr, packet)` and call `receive(addr, packet)` with what arrives.

- **Joining:** seats `2..max_seats` (seat 1 is the host's own player),
  retried until welcomed. A restarted client at the same address replaces
  its old seat. Clients are refused with a reason: `"full"`, `"closed"`
  (`can_join` said no) or `"mismatch"` with the `compat` key and the host's
  value, for example a different map.
- **Liveness:** idle clients ping every second, and the host answers.
  Either side drops the other after 6 seconds of silence. A client the host
  no longer knows is told to rejoin at once.
- **Ordering:** each connection numbers its packets; replays, stale state
  and packets from other protocols or versions are dropped.
- **State:** `host.publish(state)` sends each seat `project(state, seat)`,
  so hidden information never leaves the host.
- **Messages:** `client.send(data)` reaches `on_message(seat, data)` only
  after the game's `validate_message(data, seat)` returns a cleaned copy.
  The host talks back with `host.send(seat, data)` or `host.broadcast(data)`,
  which arrive through the client's `on_message(data)`.
- **Reliable delivery:** pass `{ reliable = true }` to any of those sends.
  The message is resent every `RESEND` (0.15 s) until acknowledged, and
  delivered once. `host.unacked(seat)` and `client.unacked()` count what is
  still in flight.
- **Events:** `host.event(data)` queues an event for every seat, and it goes
  out with the next `publish` to the client's `on_event(data)`. Like the
  state itself, it is not resent if lost.
- **Input acks:** every state carries the last client sequence number the
  host processed. `client.send` returns that number for the message it
  sent, and `client.acked` holds the latest one acknowledged, which is
  enough for client-side prediction.
- **Leaving:** `client.leave()` frees the seat at once (the host calls
  `on_leave`) and stops the client from rejoining.
- **Requests:** `client.request(data)` gets an answer from
  `on_request(seat, data)` through the client's `on_reply(request, reply)`,
  rate limited per client.

See the header of `session.lua` for every option.

## `vetrace/net/link.lua`

`Link.open(opts)` opens a `Net` UDP channel and runs a session on it.
It takes the session options plus `mode` (`"host"` or `"join"`), `channel`,
`address` or `default_address`, and `private_only` (default `true`: loopback
and private LAN ranges only). The returned link has `update()` (call every
frame), `publish(state)`, `event(data)`, `message(seat, data[, options])`,
`broadcast(data[, options])` on the host, `send(data[, options])`,
`request(data)`, `leave()`, `view()` and `problem()` on a client, plus
`seat()` and `close()`. `Link.parse_address` is available on its own.

## `vetrace/math.lua`

`clamp`, `lerp`, `lerp_angle` (the shortest way round, in radians),
`smoothstep`, and `interpolation(from, to, duration)`, whose
`advance(dt)` returns the eased alpha and whether the blend is complete.
The Rust versions in `vetrace_net` give the same results.
`yaw_target(position, target, degrees)` turns a camera's look-at target
about the vertical axis, keeping its distance and height; positive moves the
old subject right on screen, which frames a scene beside a side panel (Rust
code does the same with glam's `Quat::from_rotation_y`).

## `vetrace/graphics.lua`

Graphics quality presets built from `Rendering.set` keys. `Graphics.ORDER`
is `low`, `medium`, `high`, `ultra`; `Graphics.PRESETS[name]` is a plain
table of settings and `Graphics.LABELS[name]` its display name.
`Graphics.apply(name[, overrides])` applies one, with a game's own tuning on
top, and returns the keys the renderer refused (they are skipped, not fatal).
`Graphics.next(name)` cycles, wrapping to `low`, and `Graphics.valid(name)`
checks a saved value.

`ray_tracing` (`off`, `denoised`, `dlss`) switches hardware ray tracing,
`dlss_quality` (`quality`, `balanced`, `performance`) sets how much of it DLSS makes up,
`light_cache` remembering bounced light and `caustics` the light that glass focuses.
`ray_tracing_support` tells what the computer has; see
[ray-tracing.md](ray-tracing.md#lua).

`Rendering.get`/`set` take the post-processing keys `bloom`,
`bloom_threshold`, `bloom_intensity`, `bloom_radius`, `exposure`,
`auto_exposure`, `min_exposure`, `max_exposure`, `tone_mapper` (`off`,
`aces`, `neutral`, `reinhard`), `temperature` and `tint` (-1..1), `saturation`
(0..2), `contrast` (0.5..2), `depth_of_field`, `auto_focus`, `focus_distance`, `lens_width`,
`motion_blur` and `shutter_time`, see [post-processing.md](post-processing.md),
and the render keys
`ssao_intensity`, `ssao_radius`, `ssao_samples`, `shadow_pcf_quality`,
`shadow_max_vertices` (the shadow pass's caster budget: animated characters
and primitives go first, then the nearest meshes, and a mesh that doesn't fit
is skipped whole), `shadow_bias`, `shadow_slope_bias`, `shadow_normal_bias`
and `baked_shadow_strength` (0..1: how much realtime key-light shadows also
darken baked lightmaps and UV2 atlases, so moving characters still cast
visible shadows on baked levels), beside the existing shadow,
anti-aliasing and ambient-occlusion keys. Each preset raises
`shadow_max_vertices` along with its shadow distance.
Screen-space reflections use `ssr`, `ssr_intensity` (0..2),
`ssr_max_distance`, `ssr_max_steps` (4..96), `ssr_temporal` and
`ssr_max_roughness`. How much each pixel reflects comes from its own
material: the renderer draws a surface buffer (world normal, roughness,
metallic) while reflections are on, so polished floors, water and metal
reflect, metals more strongly head-on, and materials rougher than
`ssr_max_roughness` don't reflect at all. Custom-shader materials count as
matte. High and Ultra turn reflections on; Ultra marches longer rays and lets
slightly rougher materials reflect.
Stylized looks use `toon_shading` (0..1 blend from physically based to cel
shading), `toon_bands` (1..4), `toon_softness`, `toon_rim` and
`toon_shadow_tint` (`{r, g, b}`), which apply to every default material, and
screen-space ink outlines: `outline`, `outline_thickness`, `outline_darkness`,
`outline_saturation`, `outline_depth_threshold`, `outline_normal_threshold`,
`outline_fade_start` and `outline_fade_end`. Outlines find silhouettes from
depth and creases from the surface buffer's normals, and draw each line in a
darker, more saturated shade of the surface under it.
`Graphics.STYLES` holds art styles (`realistic`, `anime`) built from these
keys; `Graphics.style(name[, overrides])` returns one to pass as `apply`'s
overrides, so the art style stays the same across quality presets.
Rust code sets the same fields on the `PostProcessing`, `RenderSettings`,
`ScreenSpaceReflections` and `ScreenSpaceOutlines` resources. Custom
post-process passes can ask for the surface buffer with
`PostProcessInput::SceneColorDepthSurface` (binding 5).

```lua
local Graphics = Modules.require("vetrace/graphics.lua")
Graphics.apply("high", { bloom_threshold = .7 })
```

## `vetrace/humanoid.lua`

Bone maps for `Model.retarget`, which plays clips authored for one humanoid
skeleton on another. A map goes from a humanoid role (the VRM names: `hips`,
`spine`, `chest`, `upperChest`, `neck`, `head`, `left/rightShoulder`,
`UpperArm`, `LowerArm`, `Hand`, `UpperLeg`, `LowerLeg`, `Foot`, `Toes`) to the
node name a rig uses. `Humanoid.KAYKIT`, `Humanoid.VROID` and
`Humanoid.MIXAMO` cover those conventions; `Humanoid.from_vrm(doc)` reads a
VRM file's own table in tools.

`Model.retarget(target, source, source_bones, target_bones[, options])`
copies the source model's clips onto the target and returns how many it
copied. Each rotation key becomes the same world-space change on the target
bone, so rigs with different bone axes, rest poses and facings work (facing
comes from the upper legs); roles one rig lacks keep their rest pose. Both
models must still be in their rest pose, as right after `Model.load`.
Options: `clips` (names to copy, default all), `in_place` (clips whose hips
do not move, for when the game places the body itself), `translation_scale`
(default the ratio of hip heights) and `offsets` (`{ role = { x, y, z } }`
degrees, XYZ order, in the target's space, carried down the limb, e.g. to
lower arms a stocky source holds away from its body). Call it again with
other options for other clips; clips with the same name are replaced. Rust:
`vetrace_animation::retarget_player_clips` / `retarget_clip`.

`Model.bone_position(model, name)` returns a named node's position relative
to the model root (its own transform left out), or nil.

```lua
local Humanoid = Modules.require("vetrace/humanoid.lua")
local hero = Model.load("assets/characters/hero.glb", "Hero")
local clips = Model.load("assets/characters/clips.glb", "Clip source")
Model.retarget(hero, clips, Humanoid.MIXAMO, Humanoid.VROID, { clips = { "Idle", "Run" } })
Model.play(hero, "Idle")
```

## `vetrace/ui/widgets.lua`

Handles for screen-space widgets that a scene already holds (authored by
hand or with `vetrace/tools/ui.lua`). `Widgets.find(name[, opts])` wraps a
button, label or panel actor. Each handle has `show(on)`, `set_text`,
`set_enabled`, `set_fill` (button fill or panel background), `set_ink`
(label or button text colour), `set_border(rgb[, alpha])`, `clicked()` and
`hovered()`; the setters return the handle so calls chain.

A hidden panel is transparent, a hidden label has no text, and a hidden button
is transparent, textless and disabled, so it can't be clicked. Text, colours
and the enabled flag are kept while hidden and return with `show(true)`.
Setters only write a component when the value changes, so a screen can be
redrawn every frame. `opts.alpha` sets a panel's shown alpha (default .92);
`border_alpha` and `shadow_alpha` set a button's (.5 and .3).

```lua
local Widgets = Modules.require("vetrace/ui/widgets.lua")
local play = Widgets.find("Menu play")
play:set_text("Play"):show(true)
if play:clicked() then start() end
```

## Authoring tools

Scripts that generate content (scenes, sounds, collision data) run headless
with `vetrace-tool`, outside the game. They get scene, JSON, UUID, WAV and
GLB APIs plus `vetrace/tools/scene.lua` and `vetrace/tools/ui.lua`; see
[Lua authoring tools](LUA_TOOLS.md).

## Other engine helpers for scripts

- `Time.unix()`: wall-clock seconds since the Unix epoch, UTC
  (`vetrace_core::timers::unix_seconds()` in Rust).
- `Storage.read_json/write_json/read_text/write_text/exists/remove`: files
  under the project's `.vetrace/user/` folder. Runtimes built with
  `RuntimeMode::Test` use a fresh temporary folder instead, deleted when the
  runtime is dropped; `VetraceRuntime::builder(..).user_data_dir(path)`
  picks one explicitly. Rust systems read the same folder through the
  `vetrace_core::storage::UserStorage` resource (`read_json::<T>`,
  `write_json`, `read_text`, `write_text`, `exists`, `remove`). Paths that
  try to leave the folder are refused.

## Testing game scripts

Games can keep plain-Lua spec files (`tests/*_spec.lua`) that load their
modules with `dofile("assets/scripts/x.lua")` and `assert` the results.
`vetrace_scripting_lua::spec` runs them from a Rust test, with relative
paths resolved against the project and `Modules.require` serving project
files and the `vetrace/` modules:

```rust
#[test]
fn lua_specs() {
    let results = vetrace_scripting_lua::spec::run_dir("examples/my_game", "tests");
    vetrace_scripting_lua::spec::assert_all_passed(&results);
}
```
