local V = dofile("assets/scripts/veil_mirage.lua")
local s = V.new()
local players = {{alive=true},{alive=true},{alive=false},{alive=true}}
local positions = {{x=-12,z=-12},{x=2,z=3},{x=3,z=4},{x=5,z=6}}
local function cast(target)
    return V.cast(s,1,target,players,positions,function() return 1 end)
end
assert(not cast(1) and not cast(3))
local ok, delta = cast(2)
assert(ok and delta==0 and V.view(s,2).stage==1 and V.view(s,2).cue)
assert(not V.view(s,1) and not V.view(s,4))
local cue = V.view(s,2).cue
assert(not cast(2))
V.tick(s,4)
assert((cast(2)) and V.view(s,2).stage==2 and V.view(s,2).cue==cue)
local decoy = V.view(s,2).decoy
assert(decoy.x==2 and decoy.z==4.6 and decoy.owner==nil)
decoy.x=999
assert(V.view(s,2).decoy.x==2)
V.tick(s,4)
ok,delta=cast(2)
assert(ok and delta==20 and V.view(s,2).stage==3 and V.suppressed(s,2))
V.tick(s,1)
assert(not V.view(s,2).decoy and V.suppressed(s,2))
V.tick(s,4)
assert(not V.suppressed(s,2))
ok,delta=cast(2)
assert(ok and delta==0 and s.targets[2].fear==100)
assert(V.cleanse(s,2) and not V.view(s,2) and not V.cleanse(s,2))
V.tick(s,4)
assert((cast(4)))
V.tick(s,30)
assert(not V.view(s,4))
s.actors[1].energy=0
local _,_,reason=cast(2)
assert(reason=="energy")
print("Mirage stage, anonymity, cooldown, expiry, corruption, cleanse and energy tests passed")
