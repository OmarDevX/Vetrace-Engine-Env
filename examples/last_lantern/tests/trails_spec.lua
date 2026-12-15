local T = dofile("assets/scripts/trails.lua")
local state = T.new()
local positions = {{x=0,z=0},{x=1,z=0},{x=8,z=0}}
local players = {{alive=true},{alive=true},{alive=false}}
local function step(dt) T.tick(state, dt or .1, positions, players) end
step()
positions[2].z = .3; step()
assert(#T.view(state, 1, positions, 5) == 0)
positions[2].z = 1.2; positions[3].z = 1.2; step()
local prints = T.view(state, 1, positions, 5)
assert(#prints == 2 and next(T.view(state, 2, positions, 5)) == nil)
assert(prints[1].owner == nil and type(prints[1].yaw) == "number")
assert(#T.view(state, 1, positions, .4) == 0)
step(T.TTL)
assert(#state.prints == 0)
positions[2].z = 30; step()
assert(#state.prints == 0, "teleport must not draw prints")
for i = 1, 90 do positions[2].z = positions[2].z + .51; step(.02) end
assert(#state.prints == T.CAP and T.CAP <= 32)
players[2].alive = false; positions[2].z = positions[2].z + 1; step()
assert(state.tracks[2] == nil and state.prints[#state.prints].age > 0)
print("trail distance, anonymity, own exclusion, range, expiration, cap and teleport checks passed")
