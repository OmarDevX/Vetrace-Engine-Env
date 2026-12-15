local Field=dofile("assets/scripts/field.lua")
-- texlua has no Vetrace Json API; this is a trusted checked-in fixture whose
-- scalars are plain numbers, booleans, and strings, and keys are identifiers.
local f=assert(io.open("assets/maps/midnight_mall.json","r"))
local fixture=f:read("*a"); f:close()
fixture=fixture:gsub('"([%a_][%w_]*)"%s*:',"%1="):gsub("%[","{"):gsub("%]","}")
local data=assert(load("return "..fixture))()
local mall=Field.for_map("midnight_mall",data)
assert(mall==Field.for_map("midnight_mall") and mall~=Field.for_map("watch_room"))
assert(mall.bounds.max_x-mall.bounds.min_x>79 and mall.bounds.max_z-mall.bounds.min_z>27)
assert(#mall.obstacles==30)
local function p(x,z,yaw) return {x=x,z=z,yaw=yaw or 0} end
for _,seat in ipairs(mall.spawn(data.seats)) do assert(mall.walkable(seat.x,seat.z)) end
for _,node in ipairs(data.patrol) do assert(mall.walkable(node.x,node.z),node.x..","..node.z) end
for _,q in ipairs({p(-42,-7),p(-17,8),p(4,-8),p(25,8)}) do assert(mall.walkable(q.x,q.z)) end
assert(mall.location(-47,0)=="West entrance" and mall.location(25,8)=="Anchor promenade")
assert(not mall.walkable(-8,0) and not mall.walkable(0,14) and not mall.walkable(30,0))
assert(not mall.reachable({p(-25,0),p(-18,0)},1,2,12)) -- the authored west escalators
assert(mall.reachable({p(-25,10),p(-18,10)},1,2,12)) -- north bypass
assert(mall.reachable({p(-25,-10),p(-18,-10)},1,2,12)) -- south bypass

local runner=p(-47,0,math.pi)
for _=1,200 do mall.move(runner,1,0,.1) end
assert(runner.z<=mall.bounds.max_z-mall.radius and runner.z>13)
local traversal={p(26,0),p(-46,0)}
local living={{alive=true},{alive=true}}
local mem={}
for i=1,2400 do mall.bot_step(traversal,living,.05,i*.05,2,false,mem) end
assert(mall.reachable(traversal,1,2,1.6),
    "bot could not cross the playable east/west concourse: "..traversal[2].x..","..traversal[2].z)
local patrol=mall.spawn(data.seats)
local roster={{alive=true},{alive=true},{alive=true},{alive=true},{alive=true},{alive=true}}
local visited={}
mem={}
for i=1,1800 do
    mall.bot_step(patrol,roster,.05,i*.05,nil,false,mem)
    for id=2,#patrol do
        local area=mall.location(patrol[id].x,patrol[id].z)
        visited[area]=true
    end
end
assert(visited["Information atrium"] and visited["Anchor promenade"] and visited["West entrance"])
print("Mall field: authored collision, full traversal, named zones and distributed bot patrol passed")
