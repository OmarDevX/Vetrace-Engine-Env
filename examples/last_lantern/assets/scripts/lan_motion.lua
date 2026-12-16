-- Client-side presentation only. No position or client time is sent to the host.
local Motion = { SEND_PERIOD = 1/30, SNAPSHOT_PERIOD = 1/20 }
local TAU = 2*math.pi

function Motion.next_due(remaining, period)
    return period-math.max(0,-remaining)%period
end

local function copy(p)
    return {x=p.x,z=p.z,yaw=p.yaw or 0}
end

local function angle(a,b)
    return (b-a+math.pi)%TAU-math.pi
end

local function dist(a,b)
    return (a.x-b.x)^2+(a.z-b.z)^2
end

function Motion.new()
    return {tracks={}, commands={}, frames={}, serial=0,ox=0,oz=0}
end

function Motion.reset(m)
    m.tracks,m.commands,m.frames={},{},{}
    m.view,m.offset,m.draw_time,m.local_pose,m.camera,m.local_view=nil,nil,nil,nil,nil,nil
    m.last_seen,m.ox,m.oz=nil,0,0
end

-- Interpolate known positions on the host's timestamp, not on the irregular
-- receive interval. A missing/redacted pose clears that seat immediately.
function Motion.receive(m, view, now)
    if m.view==view or type(view.motion_time)~="number" then return end
    m.view,m.last_seen=view,now
    local t=view.motion_time
    local offset=now-t
    m.offset=math.min(m.offset and m.offset+.002 or offset,offset)
    for id,p in ipairs(view.players) do
        local track=m.tracks[id]
        if not p.x or not p.z or not p.alive then
            m.tracks[id]=nil
        elseif not track or track.downed~=(p.downed==true)
            or (track[#track] and dist(track[#track],p)>2.1^2) then
            m.tracks[id]={{x=p.x,z=p.z,yaw=p.yaw or 0,t=t},downed=p.downed==true}
        elseif t>track[#track].t then
            track[#track+1]={x=p.x,z=p.z,yaw=p.yaw or 0,t=t}
            if #track>8 then table.remove(track,1) end
        end
    end
end

function Motion.presentation(m, view, now)
    if not m.offset then return view.players end
    local newest=view.motion_time
    local t=math.min(newest,math.max(m.draw_time or -math.huge,now-m.offset-.105))
    m.draw_time=t
    local out={}
    for id,p in ipairs(view.players) do
        local track=m.tracks[id]
        if not track or not p.x or not p.z or not p.alive then
            out[id]=p
        else
            local old,new=track[1],track[1]
            for i=2,#track do
                new=track[i]
                if new.t>=t then break end
                old=new
            end
            local f=new.t>old.t and math.max(0,math.min(1,(t-old.t)/(new.t-old.t))) or 0
            out[id]={name=p.name,alive=p.alive,downed=p.downed,
                x=old.x+(new.x-old.x)*f,z=old.z+(new.z-old.z)*f,
                yaw=old.yaw+angle(old.yaw,new.yaw)*f}
        end
    end
    return out
end

function Motion.command(m, start)
    m.serial=m.serial%2147483646+1
    m.commands[m.serial]=start
    return m.serial
end

local function step(field, pose, input, dt)
    pose.yaw=input.yaw
    if dt<=0 or (input.forward==0 and input.strafe==0) then return end
    local old=copy(pose)
    field.move(pose,input.forward,input.strafe,dt*input.speed)
    field.restrict_gates(old,pose,input.spots)
end

-- An ack identifies the command that produced the server position and the
-- amount of that command simulated. Reapply newer inputs from local history.
function Motion.predict(m, field, view, own, now, dt, input, permitted)
    if not permitted or (m.last_seen and now-m.last_seen>.45) then
        m.local_pose,m.camera,m.local_view=nil,nil,nil
        m.frames,m.commands={},{}
        m.ox,m.oz=0,0
        return own
    end
    if not m.local_pose then
        m.local_pose,m.camera=copy(own),copy(own)
        m.local_view=view
    elseif m.local_view~=view then
        m.local_view=view
        local start=m.commands[view.move_ack or 0]
        if start then
            local anchor=start+(view.move_elapsed or 0)
            local corrected=copy(own)
            for _,f in ipairs(m.frames) do
                if f.stop>anchor then step(field,corrected,f.input,f.stop-math.max(f.start,anchor)) end
            end
            local large=dist(m.local_pose,corrected)>1.15^2
            local dx,dz=m.camera.x-corrected.x,m.camera.z-corrected.z
            m.local_pose=corrected
            m.ox,m.oz=large and 0 or dx,large and 0 or dz
        elseif dist(m.local_pose,own)>1.15^2 then
            m.local_pose,m.camera,m.frames=copy(own),copy(own),{}
            m.ox,m.oz=0,0
        end
    end
    local start=now-dt
    local frame={start=start,stop=now,input=input}
    m.frames[#m.frames+1]=frame
    while #m.frames>1 and m.frames[1].stop<now-1 do table.remove(m.frames,1) end
    for id,at in pairs(m.commands) do if at<now-1 then m.commands[id]=nil end end
    step(field,m.local_pose,input,dt)
    local decay=math.exp(-dt*16)
    m.ox,m.oz=m.ox*decay,m.oz*decay
    local x,z=m.local_pose.x+m.ox,m.local_pose.z+m.oz
    if not field.walkable(x,z) then x,z=m.local_pose.x,m.local_pose.z end
    m.camera={x=x,z=z,yaw=input.yaw,downed=own.downed}
    field.restrict_gates(m.local_pose,m.camera,input.spots)
    return m.camera
end

return Motion
