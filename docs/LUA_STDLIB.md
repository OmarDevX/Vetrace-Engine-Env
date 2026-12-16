# Lua standard library

Vetrace ships Lua modules for the plumbing most games need, so game scripts
can stay about game rules. They are compiled into the engine. Load them like
project modules:

```lua
local Timers  = Modules.require("vetrace/timers.lua")
local Check   = Modules.require("vetrace/check.lua")
local Session = Modules.require("vetrace/net/session.lua")
local Link    = Modules.require("vetrace/net/link.lua")
```

Sources are in `vetrace_scripting_lua/lua/vetrace/`, with specs in
`vetrace_scripting_lua/lua/tests/` that run in `cargo test`.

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
- **Requests:** `client.request(data)` gets an answer from
  `on_request(seat, data)` through the client's `on_reply(request, reply)`,
  rate limited per client.

See the header of `session.lua` for every option.

## `vetrace/net/link.lua`

`Link.open(opts)` opens a `Net` UDP channel and runs a session on it.
It takes the session options plus `mode` (`"host"` or `"join"`), `channel`,
`address` or `default_address`, and `private_only` (default `true`: loopback
and private LAN ranges only). The returned link has `update()` (call every
frame), `publish(state)`, `send(data)`, `request(data)`, `view()`, `seat()`,
`problem()` and `close()`. `Link.parse_address` is available on its own.

## Other engine helpers for scripts

- `Time.unix()`: wall-clock seconds since the Unix epoch, UTC.
- `Storage.read_json/write_json/read_text/write_text/exists/remove`: files
  under the project's `.vetrace/user/` folder. Runtimes built with
  `RuntimeMode::Test` use a fresh temporary folder instead, deleted when the
  runtime is dropped; `VetraceRuntime::builder(..).user_data_dir(path)`
  picks one explicitly.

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
