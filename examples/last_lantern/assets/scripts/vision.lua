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

-- Scanned prints glow red; others fade from bright cyan to dim blue with age.
Vision.COLORS={
    scanned={base={.92,.16,.14},glow={1.8,.25,.2}},
    new={base={.32,.87,.91},glow={.4,1.5,1.6}},
    recent={base={.26,.62,.78},glow={.25,.9,1.1}},
    old={base={.2,.36,.55},glow={.1,.35,.55}},
}

function Vision.style(print)
    return print.scanned and "scanned" or (Vision.COLORS[print.fresh] and print.fresh or "new")
end

local function paint(actor,style)
    local ok,m=pcall(function() return actor:get_component("vetrace.render.material") end)
    if not ok or not m then return end
    local c=Vision.COLORS[style]
    m.base_color.x,m.base_color.y,m.base_color.z=table.unpack(c.base)
    m.emissive.x,m.emissive.y,m.emissive.z=table.unpack(c.glow)
end

function Vision.draw(actors,prints)
    actors.styles=actors.styles or {}
    for id,actor in ipairs(actors) do
        local p=prints and prints[id]
        if p then
            actor:set_translation(p.x,.030,p.z)
            actor:set_rotation_euler_degrees(0,-p.yaw*180/math.pi,0)
            local style=Vision.style(p)
            if actors.styles[id]~=style then
                actors.styles[id]=style
                paint(actor,style)
            end
        else actor:set_translation(0,-45,0) end
    end
end

return Vision
