-- Rigged character visuals are independent of authoritative player positions.
-- Non-glTF players can fall back to the original scene guests.
local Guests={}

function Guests.load(self)
    local visual={rigs={},last={},visible={}}
    if not Model or not Model.available then return visual end
    for id=1,#self.rules.guests do
        local proxy=self.guests[id]
        local ok,rig=pcall(Model.load,"assets/characters/guest-"..id..".glb","Guest rig "..id)
        if ok and rig then
            visual.rigs[id]=rig
            local x,_,z=proxy:translation()
            proxy:set_translation(x,-45,z)
            rig:set_scale(.92,.92,.92)
            Model.play(rig,"Sit_Chair_Idle")
        else
            Debug.log("Last Lantern: using simple character fallback for guest "..id..": "..tostring(rig))
        end
    end
    return visual
end

-- KayKit faces local +Z while Last Lantern's original guests face -Z.
function Guests.seated(visual,id,actor,q)
    if visual.rigs[id] then actor:set_rotation_quat(-q[3],q[4],q[1],-q[2])
    else actor:set_rotation_quat(table.unpack(q)) end
end

function Guests.facing_offset(visual,id)
    return visual.rigs[id] and 180 or 0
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
