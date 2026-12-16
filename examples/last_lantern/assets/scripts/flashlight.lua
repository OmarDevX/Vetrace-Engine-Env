-- Four actual spotlight slots, not a fullscreen brightness filter. The local
-- flashlight gets first priority; nearby visible guests use the remaining slots.
local Flashlight = { RANGE=16, INTENSITY=96, SLOTS=4 }
local DEG=180/math.pi

function Flashlight.mount(hud)
    local slots={}
    for i=1,Flashlight.SLOTS do
        local actor=hud.actor("Guest flashlight "..i)
        slots[i]={actor=actor,light=hud.component(actor,"vetrace.render.spot_light"),active=false}
    end
    return slots
end

local function disable(slot)
    if slot.active then
        slot.light.intensity=0
        slot.active=false
    end
end

function Flashlight.clear(slots)
    for _,slot in ipairs(slots) do disable(slot) end
end

local function place(slot, field, pose, yaw, pitch)
    local sy,cy=math.sin(yaw),math.cos(yaw)
    local sx,cx=math.sin(pitch),math.cos(pitch)
    -- Use the actor/camera position for obstruction tests. A small sideways
    -- hand offset is checked so a light cannot originate inside a wall.
    local x,z=pose.x+.17*cy,pose.z+.17*sy
    if not field.walkable(x,z) then x,z=pose.x,pose.z end
    local reach=field.light_reach(x,z,sy*cx,-cy*cx,Flashlight.RANGE)
    slot.actor:set_translation(x,1.42+sx*.10,z)
    slot.actor:set_rotation_euler_degrees(pitch*DEG,-yaw*DEG,0)
    if slot.range~=reach then slot.light.range,slot.range=reach,reach end
    if not slot.active then
        slot.light.intensity=Flashlight.INTENSITY
        slot.active=true
    end
end

function Flashlight.update(slots,field,view,poses,camera,seat,yaw,pitch,local_on,isolated)
    if view.emp_active or isolated then Flashlight.clear(slots); return end
    local own=view.players[seat]
    local index=1
    if local_on and own.alive and not own.downed then
        place(slots[index],field,camera,yaw,pitch)
        index=index+1
    end
    local nearby={}
    for id,player in ipairs(view.players) do
        local pose=poses[id]
        if id~=seat and player.lamp and player.alive and not player.downed and player.x and pose and pose.x then
            local x,z=pose.x-camera.x,pose.z-camera.z
            local distance=x*x+z*z
            if distance<=25^2 then nearby[#nearby+1]={id=id,d=distance,pose=pose} end
        end
    end
    table.sort(nearby,function(a,b) return a.d==b.d and a.id<b.id or a.d<b.d end)
    for _,guest in ipairs(nearby) do
        if index>#slots then break end
        place(slots[index],field,guest.pose,guest.pose.yaw or 0,guest.pose.pitch or view.players[guest.id].pitch or 0)
        index=index+1
    end
    for i=index,#slots do disable(slots[i]) end
end

return Flashlight
