-- Rigged character visuals are independent of authoritative player positions.
-- Non-glTF players can fall back to the original scene guests.
local Guests={}

local Humanoid=Modules.require("vetrace/humanoid.lua")
local CLIPS={"Idle","Walking_A","Sit_Chair_Idle","Death_A_Pose"}
-- Anime guests (VRoid, facing -Z like the scene guests) borrow the KayKit
-- clips through engine retargeting. KayKit rigs face +Z.
local ANIME_SCALE=1.45
-- KayKit's sit clip lifts chibi hips onto the chair; anime legs are longer,
-- so they sit in place and the rig is moved onto the seat instead.
local SEAT_HIPS,SEAT_BACK=.8,.365

-- KayKit holds its arms away from a stocky body; lower them for slim ones
-- while standing (degrees about the anime rig's forward axis).
local STANDING_ARMS={leftUpperArm={0,0,35},rightUpperArm={0,0,-35}}

local function retarget(rig,clips)
    local copied=Model.retarget(rig,clips,Humanoid.KAYKIT,Humanoid.VROID,
        {clips={"Idle","Walking_A"},offsets=STANDING_ARMS})
    copied=copied+Model.retarget(rig,clips,Humanoid.KAYKIT,Humanoid.VROID,
        {clips={"Sit_Chair_Idle"},in_place={"Sit_Chair_Idle"}})
    return copied+Model.retarget(rig,clips,Humanoid.KAYKIT,Humanoid.VROID,{clips={"Death_A_Pose"}})
end

local function load_rig(path,name)
    local ok,rig=pcall(Model.load,path,name)
    if ok and rig then return rig end
    return nil,rig
end

function Guests.load(self)
    local visual={rigs={},kind={},seat_drop={},last={},visible={},shadow={}}
    if not Model or not Model.available then return visual end
    local clips
    for id=1,#self.rules.guests do
        local proxy=self.guests[id]
        local rig,err=load_rig("assets/characters/anime-"..id..".glb","Guest "..id.." character")
        if rig then
            if not clips then
                clips=assert(load_rig("assets/characters/guest-1.glb","Guest animation clips"))
                clips:set_translation(0,-60,0)
            end
            local ok,copied=pcall(retarget,rig,clips)
            local _,hips=Model.bone_position(rig,Humanoid.VROID.hips)
            if not ok or copied<#CLIPS or not hips then rig=nil; err=copied
            else visual.seat_drop[id]=hips*ANIME_SCALE-SEAT_HIPS end
        end
        if rig then
            visual.kind[id]="anime"
            rig:set_scale(ANIME_SCALE,ANIME_SCALE,ANIME_SCALE)
        else
            rig,err=load_rig("assets/characters/guest-"..id..".glb","Guest rig "..id)
            visual.kind[id]="kaykit"
            if rig then rig:set_scale(.92,.92,.92) end
        end
        if rig then
            visual.rigs[id]=rig
            local x,_,z=proxy:translation()
            proxy:set_translation(x,-45,z)
            Model.play(rig,"Sit_Chair_Idle")
        else
            Debug.log("Last Lantern: using simple character fallback for guest "..id..": "..tostring(err))
        end
    end
    return visual
end

-- KayKit faces local +Z while Last Lantern's original guests face -Z.
-- At high Terror, use the existing lightweight seat proxies as silhouettes.
-- Only this viewer's render entities and materials change, never physics.
function Guests.shadow(self,id,tier)
    local v=self.guest_visuals
    local proxy=self.guest_proxies[id]
    local state=v.shadow[id]
    if not state then state={}; v.shadow[id]=state end
    if state.tier~=tier then
        for _,piece in ipairs({"coat","face","hat","collar"}) do
            local actor=Scene.find_by_name("Guest "..id.." "..piece)
            local m=actor and actor:get_component("vetrace.render.material")
            if m then
                local c=m.base_color
                if not state[piece] then state[piece]={material=m,color={c.x,c.y,c.z}} end
                local old=state[piece].color
                local scale=tier>=4 and .028 or .35
                c.x,c.y,c.z=old[1]*scale,old[2]*scale,old[3]*scale
            end
        end
        state.tier=tier
    end
    return proxy
end

function Guests.reset_shadow(self,id)
    local v=self.guest_visuals
    local state=v.shadow[id]
    if not state or not state.tier then return end
    for _,piece in ipairs({"coat","face","hat","collar"}) do
        local part=state[piece]
        if part then
            local c=part.material.base_color
            c.x,c.y,c.z=table.unpack(part.color)
        end
    end
    if v.rigs[id] then
        local p=self.spawn_points[id]
        self.guest_proxies[id]:set_translation(p.x,-45,p.z)
    end
    state.tier=nil
end

function Guests.seated(visual,id,actor,q)
    if visual.kind[id]=="kaykit" then actor:set_rotation_quat(-q[3],q[4],q[1],-q[2])
    else actor:set_rotation_quat(table.unpack(q)) end
    local drop=actor==visual.rigs[id] and visual.seat_drop[id]
    if drop then
        -- Seat back is local +Z turned by q (x, y, z, w).
        local x,y,z,w=table.unpack(q)
        local bx,bz=2*(x*z+w*y),1-2*(x*x+y*y)
        local px,py,pz=actor:translation()
        actor:set_translation(px+bx*SEAT_BACK,py-drop,pz+bz*SEAT_BACK)
    end
end

function Guests.facing_offset(visual,id)
    return visual.kind[id]=="kaykit" and 180 or 0
end

function Guests.pose(visual,id,x,z,visible,field,downed,dt)
    local rig=visual.rigs[id]
    if not rig then return end
    local prev=visual.last[id]
    local walking=false
    if visible and field and not downed and prev and prev.active then
        local dx,dz=x-prev.x,z-prev.z
        local distance=math.sqrt(dx*dx+dz*dz)
        walking=distance>.003 and distance<1.6
        if walking then prev.grace=.22 end
        prev.grace=math.max(0,(prev.grace or 0)-(dt or 0))
        walking=walking or prev.grace>0
    end
    local clip=downed and "Death_A_Pose" or not field and "Sit_Chair_Idle"
        or walking and "Walking_A" or "Idle"
    if not prev or prev.clip~=clip then Model.play(rig,clip) end
    visual.last[id]={x=x,z=z,active=visible and field,clip=clip,grace=prev and prev.grace or 0}
end

return Guests
