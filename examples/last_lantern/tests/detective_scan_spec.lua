dofile("tests/modules.lua")
local Trails=dofile("assets/scripts/trails.lua")
local Field=dofile("assets/scripts/field.lua")
local Lan=dofile("assets/scripts/lan_session.lua")
local s=Trails.new()
local positions={{x=-4,z=4,yaw=0},{x=-4,z=0,yaw=0},{x=4,z=-4,yaw=0}}
local players={{name="Detective",role="Detective",alive=true},
    {name="Mara",role="Mafia",alive=true},{name="Town",role="Town",alive=true}}
s.prints={
    {x=-4,z=3,owner=1,age=0,yaw=0},
    {x=-4,z=3,owner=2,age=.4,yaw=0},
    {x=-4,z=2.5,owner=2,age=1.3,yaw=0},
    {x=-4,z=2,owner=2,age=2.3,yaw=0},
    {x=-4,z=1.5,owner=2,age=3.3,yaw=0},
}
assert(not Trails.view(s,1,positions,10)[1].owner)
positions[1].yaw=math.pi
assert(not Trails.scan(s,1,positions,players,Field))
positions[1].yaw=0
for age=0,2 do
    local hit=assert(Trails.scan(s,1,positions,players,Field))
    assert(hit.name=="Mara" and hit.age==age and hit.direction=="N")
end
assert(not Trails.scan(s,1,positions,players,Field))
local result,left=Trails.scan_view(s,1)
assert(result.name=="Mara" and left==0)
assert(Trails.scan_view(s,3)==nil)
local host={phase="night",players=players,vision_views={[1]={on=true,scan=result}}}
assert(Lan.project(host,1).vision.scan.name=="Mara")
assert(not Lan.project(host,3).vision)
print("Detective aimed scans, limits and private projection passed")
local channel=Trails.new()
channel.prints={{x=-4,z=3,owner=2,age=1,yaw=0}}
assert(Trails.begin_scan(channel,1,positions,Field))
assert(not Trails.begin_scan(channel,1,positions,Field))
assert(not Trails.tick_scan(channel,1,1,true,positions,players,Field))
local before,count,windup=Trails.scan_view(channel,1)
assert(not before and count==3 and windup==.25)
assert(Trails.tick_scan(channel,1,.25,true,positions,players,Field).name=="Mara")
channel.prints={{x=-4,z=3,owner=2,age=1,yaw=0}}
assert(Trails.begin_scan(channel,1,positions,Field))
Trails.tick_scan(channel,1,.5,false,positions,players,Field)
assert(select(2,Trails.scan_view(channel,1))==2)
assert(Trails.begin_scan(channel,1,positions,Field))
positions[1].yaw=math.pi
Trails.tick_scan(channel,1,1.25,true,positions,players,Field)
assert(select(2,Trails.scan_view(channel,1))==2 and not select(3,Trails.scan_view(channel,1)))
print("Detective scan wind-up and cancellation passed")
