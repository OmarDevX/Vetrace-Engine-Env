local Vision = {MAX=6, RECHARGE=.7}

function Vision.new() return {on=false, charge=Vision.MAX} end

function Vision.toggle(v)
    if v.on then v.on=false; return true end
    if v.charge<.5 then return false end
    v.on=true
    return true
end

function Vision.tick(v,dt)
    if v.on then
        v.charge=math.max(0,v.charge-dt)
        if v.charge<=0 then v.on=false end
    else v.charge=math.min(Vision.MAX,v.charge+dt*Vision.RECHARGE) end
end

function Vision.actors(hud,cap)
    local actors={}
    for id=1,cap do actors[id]=hud.actor("Trail mark "..id) end
    return actors
end

function Vision.draw(actors,prints)
    for id,actor in ipairs(actors) do
        local p=prints and prints[id]
        if p then
            actor:set_translation(p.x,.030,p.z)
            actor:set_rotation_euler_degrees(0,-p.yaw*180/math.pi,0)
        else actor:set_translation(0,-45,0) end
    end
end

return Vision
