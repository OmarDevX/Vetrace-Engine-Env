local VMath = Modules.require("vetrace/math.lua")
local function near(a, b) return math.abs(a - b) < 1e-6 end

assert(VMath.clamp(5, 0, 3) == 3 and VMath.clamp(-1, 0, 3) == 0 and VMath.clamp(2, 0, 3) == 2)
assert(VMath.lerp(10, 20, .25) == 12.5)
-- Angles take the short way round, matching the Rust lerp_angle.
assert(near(VMath.lerp_angle(0, math.pi * 1.5, .5), -math.pi / 4))
assert(near(VMath.lerp_angle(math.pi * 1.5, 0, .5), math.pi * 1.75))
assert(near(VMath.lerp_angle(.2, .4, .5), .3))
assert(VMath.smoothstep(0) == 0 and VMath.smoothstep(1) == 1 and VMath.smoothstep(.5) == .5 and VMath.smoothstep(2) == 1)

local blend = VMath.interpolation({ x = 0 }, { x = 8 }, .5)
local alpha, done = blend.advance(.25)
assert(alpha == .5 and not done)
alpha, done = blend.advance(-1)
assert(alpha == .5 and not done, "negative dt does not rewind")
alpha, done = blend.advance(.5)
assert(alpha == 1 and done and VMath.lerp(blend.from.x, blend.to.x, alpha) == 8)
assert(select(2, VMath.interpolation(0, 1, 0).advance(0.001)), "zero duration finishes at once")
print("math ok")
