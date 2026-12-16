-- Doors, lockers and closets display only authored art plus the viewer-approved
-- world rows. Each scene carries art only for the kinds its layout places.
local View = {}
local RENDERABLE = "vetrace.render.renderable"
local MATERIAL = "vetrace.render.material"
local HIDE = -10000
local DEG = 180/math.pi
local locked, available = {.98,.24,.08}, {.19,.76,.51}
local glow_locked, glow_available = {.22,.037,.009}, {.021,.115,.055}

View.KINDS = {"door","locker","closet"}
View.SWING = {door=94, locker=106, closet=100}

function View.mount(hud)
    local actors = {}
    for id=1,6 do
        local name = "World node "..id
        local node = {root=hud.actor(name), kinds={}, shown=false, swing=0}
        for _,kind in ipairs(View.KINDS) do
            local part = name.." "..kind
            if Scene.find_by_name(part) then
                local meshes = {}
                for _,actor in ipairs(Scene.find_all_by_tag(part)) do
                    meshes[#meshes+1] = hud.component(actor,RENDERABLE)
                end
                assert(#meshes>0,"Missing World furniture meshes: "..part)
                node.kinds[kind] = {
                    meshes=meshes,
                    root=hud.actor(part),
                    hinge=hud.actor(part.." hinge"),
                    status=hud.component(hud.actor(part.." indicator"),MATERIAL),
                }
            end
        end
        assert(next(node.kinds),"World node "..id.." has no furniture art")
        actors[id] = node
    end
    return actors
end

local function show(part, visible)
    for _,mesh in ipairs(part.meshes) do mesh.visible=visible end
    part.root:set_translation(visible and 0 or HIDE,0,0)
end

local function color3(field,rgb)
    field.x,field.y,field.z=rgb[1],rgb[2],rgb[3]
end

function View.draw(actors, rows, dt)
    local by_id = {}
    for _,row in pairs(rows or {}) do
        if type(row)=="table" and type(row.id)=="number" then by_id[row.id]=row end
    end
    dt=math.max(0,math.min(dt or 1/60,.25))
    for id,node in ipairs(actors) do
        local row=by_id[id]
        local kind=row and row.kind
        local part=node.kinds[kind]
        if part and type(row.x)=="number" and type(row.z)=="number" then
            local yaw=type(row.yaw)=="number" and row.yaw or 0
            local open=row.open==true
            if not node.shown or node.kind~=kind then
                if node.kind and node.kind~=kind then show(node.kinds[node.kind],false) end
                show(part,true)
                node.swing=open and 1 or 0
                node.angle=nil
                node.locked=nil
            end
            if not node.shown or node.x~=row.x or node.z~=row.z then
                node.root:set_translation(row.x,0,row.z)
            end
            if not node.shown or node.yaw~=yaw then node.root:set_rotation_euler_degrees(0,-yaw*DEG,0) end
            local target = open and 1 or 0
            if node.swing<target then node.swing=math.min(target,node.swing+dt*3.6)
            elseif node.swing>target then node.swing=math.max(target,node.swing-dt*3.6) end
            local t=node.swing
            local angle=View.SWING[kind]*t*t*(3-2*t)
            if node.angle~=angle then
                part.hinge:set_rotation_euler_degrees(0,angle,0)
                node.angle=angle
            end
            local is_locked=row.locked==true
            if node.locked~=is_locked then
                color3(part.status.base_color,is_locked and locked or available)
                -- Some compatibility materials only expose diffuse color.
                if part.status.emissive then color3(part.status.emissive,is_locked and glow_locked or glow_available) end
                node.locked=is_locked
            end
            node.shown,node.kind,node.x,node.z,node.yaw=true,kind,row.x,row.z,yaw
        elseif node.shown then
            -- Remove all renderer/shadow draws and park the subtree offstage.
            node.root:set_translation(HIDE,HIDE,HIDE)
            show(node.kinds[node.kind],false)
            node.shown,node.kind,node.swing=false,nil,0
        end
    end
end

return View
