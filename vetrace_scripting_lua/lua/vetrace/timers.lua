-- Vetrace standard library: timers.
--
--   local Timers = Modules.require("vetrace/timers.lua")
--
-- Two styles, use whichever fits:
--
-- * Plain-data timers (countdown, interval, cooldown) are ordinary tables
--   that can live inside saved or networked state and be copied freely.
--   Advance them with the functions below; nothing runs behind your back.
-- * A scheduler runs callbacks after a delay or on a period.
--
-- Times are seconds. Negative or non-finite dt is treated as 0.
local Timers = {}

local function step(dt)
    if type(dt) ~= "number" or dt ~= dt or dt <= 0 or dt == math.huge then return 0 end
    return dt
end

local function seconds(value, name)
    if type(value) ~= "number" or value ~= value or value < 0 or value == math.huge then
        error((name or "seconds") .. " must be a finite number >= 0", 3)
    end
    return value
end

---------------------------------------------------------------- countdown --

-- A one-shot countdown. Fields: duration, remaining.
function Timers.countdown(duration)
    duration = seconds(duration, "duration")
    return { duration = duration, remaining = duration }
end

-- Advance a countdown. Returns true on the call that reaches zero, once.
function Timers.tick(timer, dt)
    if not timer or timer.remaining <= 0 then return false end
    timer.remaining = timer.remaining - step(dt)
    -- Snap float noise (e.g. 4 - 3.9 - 0.1) so a timer never lingers at 1e-16.
    if timer.remaining <= 1e-9 then timer.remaining = 0 end
    return timer.remaining <= 0
end

function Timers.done(timer)
    return timer == nil or timer.remaining <= 0
end

-- Restart, optionally with a new duration.
function Timers.reset(timer, duration)
    if duration ~= nil then timer.duration = seconds(duration, "duration") end
    timer.remaining = timer.duration
    return timer
end

-- 0 at the start, 1 when finished.
function Timers.progress(timer)
    if not timer or timer.duration <= 0 then return 1 end
    return 1 - timer.remaining / timer.duration
end

-- Whole seconds left, rounded up, for countdown displays ("3, 2, 1").
function Timers.display(timer)
    return timer and math.ceil(math.max(0, timer.remaining) - 1e-9) or 0
end

-- Scale the time left and the duration together (e.g. a "longer night" rule).
function Timers.scale(timer, factor)
    factor = seconds(factor, "factor")
    timer.duration, timer.remaining = timer.duration * factor, timer.remaining * factor
    return timer
end

----------------------------------------------------------------- interval --

-- Fires every `period` seconds. `first` is the delay before the first fire
-- (default: the full period; 0 fires on the first update).
function Timers.interval(period, first)
    period = seconds(period, "period")
    assert(period > 0, "period must be > 0")
    return { period = period, wait = first == nil and period or seconds(first, "first") }
end

-- Advance an interval. Returns how many times it fired this step (0 if none).
-- `max_catch_up` caps that count after a long frame (default 1, which drops
-- missed fires: right for resends and heartbeats).
function Timers.due(interval, dt, max_catch_up)
    interval.wait = interval.wait - step(dt)
    if interval.wait > 1e-9 then return 0 end
    local fired = 1 + math.floor(-interval.wait / interval.period + 1e-9)
    local cap = max_catch_up or 1
    if fired > cap then
        fired = cap
        interval.wait = interval.period
    else
        interval.wait = interval.wait + fired * interval.period
    end
    return fired
end

-- Fire on the next update, then resume the period.
function Timers.trigger(interval)
    interval.wait = 0
    return interval
end

-- Start a full period from now (e.g. after sending early for another reason).
function Timers.restart(interval, period)
    if period ~= nil then
        period = seconds(period, "period")
        assert(period > 0, "period must be > 0")
        interval.period = period
    end
    interval.wait = interval.period
    return interval
end

----------------------------------------------------------------- cooldown --

-- Something usable once every `duration` seconds, ready at the start.
function Timers.cooldown(duration)
    return { duration = seconds(duration, "duration"), remaining = 0 }
end

-- If ready, start the cooldown and return true; otherwise false.
function Timers.use(cooldown)
    if cooldown.remaining > 0 then return false end
    cooldown.remaining = cooldown.duration
    return true
end

Timers.ready = Timers.done

---------------------------------------------------------------- scheduler --

-- Callback scheduler. Call scheduler:update(dt) once a frame.
--   local s = Timers.scheduler()
--   local h = s:after(2, function() ... end)
--   s:every(0.5, function(handle) ... end)   -- handle:cancel() to stop
--   s:cancel(h); s:pause(true); s:clear()
local Scheduler = {}

function Timers.scheduler()
    local scheduler = { entries = {}, next_id = 0, paused = false, now = 0 }
    -- Games run without setmetatable, so each scheduler carries its methods.
    for name, method in pairs(Scheduler) do scheduler[name] = method end
    return scheduler
end

local function add(self, delay, period, fn)
    assert(type(fn) == "function", "callback must be a function")
    self.next_id = self.next_id + 1
    local entry = { id = self.next_id, at = self.now + delay, period = period, fn = fn, scheduler = self }
    entry.cancel = function() self:cancel(entry) end
    self.entries[#self.entries + 1] = entry
    return entry
end

function Scheduler:after(delay, fn)
    return add(self, seconds(delay, "delay"), nil, fn)
end

function Scheduler:every(period, fn, first)
    period = seconds(period, "period")
    assert(period > 0, "period must be > 0")
    return add(self, first == nil and period or seconds(first, "first"), period, fn)
end

function Scheduler:cancel(handle)
    if handle then handle.cancelled = true end
end

function Scheduler:pause(paused)
    self.paused = paused ~= false
end

function Scheduler:clear()
    for _, entry in ipairs(self.entries) do entry.cancelled = true end
    self.entries = {}
end

function Scheduler:pending()
    local count = 0
    for _, entry in ipairs(self.entries) do
        if not entry.cancelled then count = count + 1 end
    end
    return count
end

-- Runs due callbacks in time order (ties in creation order). A repeating
-- callback runs at most once per update and skips periods a long frame
-- missed. Callbacks may add or cancel entries.
function Scheduler:update(dt)
    if self.paused then return end
    self.now = self.now + step(dt)
    local due = {}
    for _, entry in ipairs(self.entries) do
        if not entry.cancelled and entry.at <= self.now + 1e-9 then due[#due + 1] = entry end
    end
    table.sort(due, function(a, b)
        if a.at ~= b.at then return a.at < b.at end
        return a.id < b.id
    end)
    for _, entry in ipairs(due) do
        if not entry.cancelled then
            if entry.period then
                entry.at = entry.at + entry.period
                -- After a long frame, skip missed periods instead of bursting,
                -- staying on the original schedule.
                if entry.at <= self.now + 1e-9 then
                    local missed = math.floor((self.now - entry.at) / entry.period + 1e-9) + 1
                    entry.at = entry.at + missed * entry.period
                end
            else
                entry.cancelled = true
            end
            entry.fn(entry)
        end
    end
    local live = {}
    for _, entry in ipairs(self.entries) do
        if not entry.cancelled then live[#live + 1] = entry end
    end
    self.entries = live
end

return Timers
