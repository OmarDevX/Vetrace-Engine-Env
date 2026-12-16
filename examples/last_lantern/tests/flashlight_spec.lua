dofile("tests/modules.lua")
local Field=dofile("assets/scripts/field.lua").for_map("watch_room")
local Flashlight=dofile("assets/scripts/flashlight.lua")
local Protocol=dofile("assets/scripts/lan_session.lua")
local slots={}
for i=1,Flashlight.SLOTS do
    local a={}
    a.set_translation=function(self,x,y,z) self.x,self.y,self.z=x,y,z end
    a.set_rotation_euler_degrees=function(self,pitch,yaw) self.pitch,self.yaw=pitch,yaw end
    slots[i]={actor=a,light={intensity=0}}
end
local view={phase="night",players={{alive=true,x=0,z=4,yaw=0},{alive=true,x=4,z=4,yaw=0,lamp=true,pitch=-.1}}}
local pose=view.players[1]
Flashlight.update(slots,Field,view,view.players,pose,1,0,0,true,false)
assert(slots[1].light.intensity>0 and slots[1].light.range<4)
assert(slots[2].light.intensity>0 and slots[2].actor.pitch<0)
view.emp_active=true
Flashlight.update(slots,Field,view,view.players,pose,1,0,0,true,false)
for _,s in ipairs(slots) do assert(s.light.intensity==0) end
view.emp_active=false
Flashlight.update(slots,Field,view,view.players,pose,1,.5,0,true,false)
assert(slots[1].light.intensity>0 and slots[1].actor.yaw<0)
Flashlight.update(slots,Field,view,view.players,pose,1,0,0,true,true)
for _,s in ipairs(slots) do assert(s.light.intensity==0) end
view.players[1].role="Witch"
view.players[2].role="Civilian"
view.emp_remaining=4
local projected=Protocol.project(view,1)
assert(projected.players[2].x and not projected.players[2].lamp)
view.emp_remaining=0
assert(Protocol.project(view,1).players[2].lamp)
view.isolated={[2]=true}
assert(not Protocol.project(view,1).players[2].lamp)
print("Flashlight cone placement, wall reach, remote lights, EMP, and realm redaction passed")
