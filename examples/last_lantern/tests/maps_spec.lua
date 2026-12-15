local maps = dofile("assets/scripts/maps.lua")
local Field = dofile("assets/scripts/field.lua")
local Watch = Field.for_map("watch_room")
local Yard = Field.for_map("signal_yard")
assert(Watch == Field and Watch ~= Yard and Field.for_map("no_such_map") == nil)
for _, map in pairs(maps) do
    assert(map.label and map.camera_position[3] and map.night_light > 0)
    local file = assert(io.open(map.scene,"r"))
    assert(#file:read("*a") > 100)
    file:close()
end

local function pos(x,z,yaw) return {x=x,z=z,yaw=yaw or 0} end
-- New signal house blocks both an aimed interaction and wall-crossing.
local ps = {pos(7,-3),pos(7,-9)}
assert(not Yard.reachable(ps,1,2,8))
assert(Watch.reachable(ps,1,2,8))
for _=1,30 do Yard.move(ps[1],1,0,.15) end
assert(ps[1].z >= -4.6+Yard.radius and ps[1].z < -4.1)

-- Yard perimeter differs from the lodge, and both outer lanes are navigable.
local p=pos(10,8,math.pi/2)
for _=1,40 do Yard.move(p,1,0,.13) end
assert(p.x>11.5 and p.x<=12-Yard.radius)
local chase={pos(7,-3),pos(7,-9)}
local players={{alive=true},{alive=true}}
for i=1,440 do Yard.bot_step(chase,players,.05,i*.05,2,true) end
assert(Yard.reachable(chase,1,2,2))
print("map manifest, isolated geometry, sight lines, and Signal Yard bot navigation passed")
