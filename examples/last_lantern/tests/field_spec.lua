local Field = dofile("assets/scripts/field.lua")
local function near(a,b) assert(math.abs(a-b)<.001, tostring(a).." vs "..tostring(b)) end
local function pos(x,z,yaw) return {x=x,z=z,yaw=yaw or 0} end

local spawn = Field.spawn({{0,3},{x=3,z=0}})
near(spawn[1].yaw,0)
near(spawn[2].yaw,-math.pi/2)
local p,q=pos(0,6),pos(0,6)
Field.move(p,1,0,.1)
Field.move(q,1,1,.1)
near(p.z,5.62)
near(math.sqrt(q.x*q.x+(q.z-6)^2),.38)

p=pos(0,3)
for _=1,100 do Field.move(p,1,0,.25) end
assert(p.z >= 2.13 + Field.radius and p.z < 2.55)
p=pos(8,4,math.pi/2)
for _=1,100 do Field.move(p,1,0,.25) end
assert(p.x <= 9-Field.radius and p.x > 8.5)
p=pos(2,3)
Field.move(p,1,1,.2)
assert(p.x>2 and p.z<3)

local positions={pos(0,3),pos(0,-3),pos(-3,3),pos(-3,1),pos(-3,0)}
local alive={{alive=true},{alive=true},{alive=true},{alive=true},{alive=true}}
assert(not Field.reachable(positions,1,2,10))
assert(not Field.reachable(positions,3,4,1))
assert(Field.reachable(positions,3,4,3))
assert(Field.aim(positions,alive,3,4)==4)
alive[4].alive=false
assert(Field.aim(positions,alive,3,4)==5)
assert(Field.aim(positions,alive,4,4)==nil)

-- Mafia must navigate around the table to a stationary guest on the opposite side.
local chase={pos(0,3.5),pos(0,-3.5)}
local players={{alive=true},{alive=true}}
for i=1,300 do Field.bot_step(chase,players,.05,i*.05,2,true) end
assert(Field.reachable(chase,2,1,1.8))
assert(not Field.reachable(chase,2,1,.6))

print("field movement, collision, aim, and bot navigation passed")
