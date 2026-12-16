dofile("tests/modules.lua")
local Motion=dofile("assets/scripts/lan_motion.lua")
local Field=dofile("assets/scripts/field.lua").for_map("watch_room")
local Lan=dofile("assets/scripts/lan_session.lua")

local function at(t,x,yaw,visible)
    return {motion_time=t,players={
        {x=-5,z=4,yaw=0,alive=true},
        {x=visible~=false and x or nil,z=visible~=false and 5 or nil,yaw=yaw,alive=true},
    }}
end

local m=Motion.new()
local previous, largest, raw_largest, raw_old=nil,0,0,nil
local queue={}
-- Irregular deliveries: 3 snapshots delayed, 2 lost. The buffer must still
-- show forward motion in between packets without jumping to a future pose.
for n=0,89 do
    local now=n/60
    if n%3==0 and n~=21 and n~=48 then
        local delay=n%12==0 and 3 or n%9==0 and 2 or 1
        queue[#queue+1]={arrival=n+delay,view=at(now,-4+2*now,n<30 and 3.13 or -3.13)}
    end
    local view=m.view
    for _,p in ipairs(queue) do
        if p.arrival<=n and (not view or p.view.motion_time>view.motion_time) then view=p.view end
    end
    if view then
        Motion.receive(m,view,now)
        local pose=Motion.presentation(m,view,now)[2]
        if n>20 and previous then
            assert(pose.x>=previous-1e-7)
            largest=math.max(largest,pose.x-previous)
            raw_largest=math.max(raw_largest,view.players[2].x-raw_old)
            assert(math.abs(pose.yaw)>3,"yaw must cross the wrap seam on the short arc")
        end
        previous,raw_old=pose.x,view.players[2].x
    end
end
assert(largest<.05 and raw_largest>.09, "buffer interpolates between irregular packets")
local hidden=at(1.6,0,0,false)
Motion.receive(m,hidden,1.61)
assert(Motion.presentation(m,hidden,1.61)[2].x==nil and not m.tracks[2])
local shown=at(1.65,3,0)
Motion.receive(m,shown,1.66)
assert(Motion.presentation(m,shown,1.66)[2].x==3,"no ghost pose after EMP or detention")

local speed,dt=3.8,1/60
m=Motion.new()
local own={x=-5,z=4,yaw=0,alive=true}
local view={move_speed=1,players={own}}
local input={yaw=0,forward=1,strafe=0,speed=1}
local id=Motion.command(m,0)
for n=1,10 do
    local pose=Motion.predict(m,Field,view,own,n*dt,dt,input,true)
    assert(math.abs(pose.z-(4-n*dt*speed))<.00001,"first-person movement must not wait for a packet")
end
local ack={x=-5,z=4-4*dt*speed,yaw=0,alive=true}
local result=Motion.predict(m,Field,{move_ack=id,move_elapsed=4*dt},ack,11*dt,dt,input,true)
assert(math.abs(result.z-(4-11*dt*speed))<.00001,"replay should keep movement continuous")
local stopped={yaw=0,forward=0,strafe=0,speed=1}
local stop=Motion.command(m,11*dt)
local pos=Motion.predict(m,Field,m.local_view,ack,12*dt,dt,stopped,true)
assert(math.abs(pos.z-result.z)<.00001,"release stops on the local frame")
local block={x=-5,z=4-11*dt*speed+.12,yaw=0,alive=true}
local current={move_ack=stop,move_elapsed=dt}
local corrected=Motion.predict(m,Field,current,block,13*dt,dt,stopped,true)
assert(corrected.z>pos.z and corrected.z<block.z,"minor corrections should ease, not snap")
for n=14,45 do corrected=Motion.predict(m,Field,current,block,n*dt,dt,stopped,true) end
assert(math.abs(corrected.z-block.z)<.0001,"camera settles to server truth")
assert(Motion.predict(m,Field,current,block,46*dt,dt,input,false)==block and not m.local_pose)
local wire={motion_time=5,players={{name="Host",alive=true,move_ack=17},{name="Guest",alive=true,move_ack=29,move_elapsed=.02,move_speed=.7}}}
local personal=Lan.project(wire,2)
assert(personal.move_ack==29 and personal.move_elapsed==.02 and personal.move_speed==.7)
assert(personal.players[1].move_ack==nil and personal.players[2].move_ack==nil)
local a,b={x=-5,z=4},{x=-5,z=4.2}
Field.restrict_gates(a,b,{{x=-5,z=4.8,locked=true}})
assert(a.x==b.x and a.z==b.z)
print("LAN motion: dropped and jittered snapshots, yaw wrap, redaction, instant input, replay, stop, corrections, gates, and ack privacy passed")
