-- Vetrace standard library: small math helpers for smoothing networked
-- values. Mirrors the Rust side (`vetrace_net::replication::lerp_angle` and
-- `ComponentInterpolationState`) so both languages blend the same way.
--
--   local VMath = Modules.require("vetrace/math.lua")
--   local blend = VMath.interpolation(old_pos, new_pos, 0.1)
--   -- each frame:
--   local alpha, done = blend.advance(dt)
--   x = VMath.lerp(blend.from.x, blend.to.x, alpha)
local VMath = {}

local TAU = math.pi * 2

function VMath.clamp(value, low, high)
    if value < low then return low end
    if value > high then return high end
    return value
end

function VMath.lerp(a, b, t)
    return a + (b - a) * t
end

-- Shortest-path blend between two angles in radians.
function VMath.lerp_angle(a, b, t)
    local delta = math.fmod(b - a, TAU)
    if delta > math.pi then delta = delta - TAU end
    if delta < -math.pi then delta = delta + TAU end
    return a + delta * t
end

-- 0..1 eased with 3t^2 - 2t^3 (t is clamped first).
function VMath.smoothstep(t)
    t = VMath.clamp(t, 0, 1)
    return t * t * (3 - 2 * t)
end

-- A blend from `from` to `to` over `duration` seconds (at least 1 ms).
-- advance(dt) returns the eased alpha and whether the blend is complete.
function VMath.interpolation(from, to, duration)
    local blend = { from = from, to = to, age = 0, duration = math.max(duration or 0, 0.001) }
    function blend.advance(dt)
        blend.age = blend.age + math.max(dt or 0, 0)
        local alpha = VMath.clamp(blend.age / blend.duration, 0, 1)
        return VMath.smoothstep(alpha), alpha >= 1
    end
    return blend
end

return VMath
