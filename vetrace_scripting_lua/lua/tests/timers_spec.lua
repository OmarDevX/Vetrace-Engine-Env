local Timers = Modules.require("vetrace/timers.lua")
local function near(a, b) return math.abs(a - b) < 1e-6 end

-- Countdown: fires once, clamps at zero, ignores bad dt.
local t = Timers.countdown(1)
assert(not Timers.tick(t, .4) and near(t.remaining, .6))
assert(not Timers.tick(t, -5) and not Timers.tick(t, 0/0) and not Timers.tick(t, math.huge) and near(t.remaining, .6))
assert(Timers.display(t) == 1 and near(Timers.progress(t), .4))
assert(Timers.tick(t, 1) and t.remaining == 0 and Timers.done(t))
assert(not Timers.tick(t, 1), "fires once")
Timers.reset(t, 3)
assert(t.duration == 3 and t.remaining == 3 and Timers.display(t) == 3)
Timers.tick(t, 1)
Timers.scale(t, 1.5)
assert(near(t.duration, 4.5) and near(t.remaining, 3))
assert(Timers.done(nil) and Timers.display(nil) == 0)
assert(not pcall(Timers.countdown, -1) and not pcall(Timers.countdown, 0/0))
assert(Timers.display(Timers.countdown(2.001)) == 3)
assert(Timers.display({ remaining = 3 - .1 * 10 }) == 2, "float noise doesn't add a second")
assert(Timers.display({ remaining = 2 }) == 2, "exact seconds don't round up")
-- Countdowns are plain data: they survive a JSON-style copy.
local copy = { duration = t.duration, remaining = t.remaining }
assert(not Timers.tick(copy, 1))

-- Interval: fixed rate, catch-up capped, can fire at once.
local i = Timers.interval(.5)
assert(Timers.due(i, .3) == 0 and Timers.due(i, .2) == 1 and Timers.due(i, .49) == 0)
assert(Timers.due(i, .01) == 1)
assert(Timers.due(i, 2) == 1, "missed fires are dropped by default")
assert(near(i.wait, .5), "and the period restarts")
assert(Timers.due(i, 2, 10) == 4, "or caught up when asked")
local now = Timers.interval(2, 0)
assert(Timers.due(now, 0) == 1 and Timers.due(now, 1.9) == 0 and Timers.due(now, .1) == 1)
Timers.trigger(now)
assert(Timers.due(now, 0) == 1)
assert(not pcall(Timers.interval, 0))
Timers.restart(now, .25)
assert(now.period == .25 and Timers.due(now, .2) == 0 and Timers.due(now, .05) == 1)
assert(not pcall(Timers.restart, now, 0))
-- Sixty 1/60 s frames make exactly one fire of a 1 s interval.
local frames, fired = Timers.interval(1), 0
for _ = 1, 60 do fired = fired + Timers.due(frames, 1 / 60) end
assert(fired == 1, fired)

-- Cooldown: ready at start, blocked until it runs down.
local c = Timers.cooldown(4)
assert(Timers.ready(c) and Timers.use(c) and not Timers.use(c))
Timers.tick(c, 3.9)
assert(not Timers.ready(c))
Timers.tick(c, .1)
assert(Timers.use(c))

-- Scheduler: order, repeats, cancel, pause, callbacks that schedule.
local s, log = Timers.scheduler(), {}
s:after(1, function() log[#log + 1] = "b" end)
s:after(.5, function() log[#log + 1] = "a" end)
local tick = s:every(.4, function() log[#log + 1] = "t" end)
local doomed = s:after(.2, function() log[#log + 1] = "never" end)
s:cancel(doomed)
s:update(1)
assert(table.concat(log) == "tab", table.concat(log))
s:update(.2)
assert(table.concat(log) == "tabt")
tick:cancel()
s:update(5)
assert(table.concat(log) == "tabt" and s:pending() == 0)
s:pause(true)
s:after(0, function() log[#log + 1] = "p" end)
s:update(1)
assert(table.concat(log) == "tabt")
s:pause(false)
s:update(0)
assert(table.concat(log) == "tabtp")
local chain = 0
s:after(.1, function() chain = chain + 1; s:after(.1, function() chain = chain + 1 end) end)
s:update(.1); s:update(.1)
assert(chain == 2)
local every = s:every(1, function(handle) chain = chain + 1; if chain == 4 then handle:cancel() end end, 0)
s:update(0); s:update(10); s:update(1)
assert(chain == 4 and every.cancelled, "repeat runs once per update, and can stop itself")
s:after(1, function() error("cleared") end)
s:clear()
s:update(2)
print("timers ok")
