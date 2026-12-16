-- Fictional interactive map objects and hazard meters. All values are tuning
-- defaults for Last Lantern. Roblox parity has not been established.
local Veil = {
    AUDITED_CLOUD_SECONDS=14, AUDITED_EXPOSURE_SECONDS=10,
    REACH=2.1, LOCK_GAIN=5, CLOUD_SECONDS=8, CLOUD_RADIUS=2.35,
    CLOUD_LIMIT=2, CLOUDS_PER_NIGHT=2, EXPOSURE_LIMIT=100,
    EXPOSURE_GAIN=29, EXPOSURE_DECAY=10,
}
local layouts={
    midnight_mall={
        {id="west_entry",x=-42,z=-7},{id="escalator_gate",x=-17,z=8},
        {id="central_gallery",x=4,z=-8},{id="east_anchor",x=25,z=8},
    },
    lantern_town={
        {id="mill_gate",x=-21.25,z=-37.5},{id="market_well",x=9,z=-13},
        {id="weavers_lane",x=-37.5,z=21},{id="bakers_lane",x=37.5,z=-21},
    },
    watch_room={
        {id="west_crate",x=-4.65,z=-5.5},{id="east_crate",x=4.65,z=-5.5},
        {id="south_gate",x=0,z=6.8},
    },
    signal_yard={
        {id="generator_gate",x=-7.2,z=-2.9},{id="signal_crate",x=7.1,z=-3.7},
        {id="cargo_gate",x=5.5,z=5.0},
    },
}

local function finite(n)
    return type(n)=="number" and n==n and math.abs(n)<math.huge
end

local function living(player)
    return player and player.alive and not player.downed and not player.isolated
end

local function permitted(phase,players,positions,id,role)
    local p, pos=players[id],positions[id]
    return phase=="night" and living(p) and p.role==role and pos and finite(pos.x) and finite(pos.z)
end

local function near(a,b,r)
    if not a or not b or not finite(a.x) or not finite(a.z) or not finite(b.x) or not finite(b.z) then
        return false
    end
    local dx,dz=a.x-b.x,a.z-b.z
    return dx*dx+dz*dz<=r*r
end

function Veil.new(map_id,audited)
    local s={spots={},ordered={},clouds={},exposure={},fear={},downed={},
        credited={},casts={},next_cloud=0,audited=audited==true}
    for _,a in ipairs(layouts[map_id or "watch_room"] or {}) do
        local spot={id=a.id,x=a.x,z=a.z,locked=false}
        s.spots[a.id]=spot
        s.ordered[#s.ordered+1]=spot
    end
    return s
end

function Veil.reset_night(s)
    s.clouds,s.casts,s.credited={},{},{}
    s.exposure,s.fear,s.downed={},{},{}
    for _, spot in ipairs(s.ordered) do spot.locked=false end
end

function Veil.lock(s,phase,players,positions,id,spot_id,_corruption)
    local spot=s.spots[spot_id]
    if not permitted(phase,players,positions,id,"Saboteur") or not near(positions[id],spot,Veil.REACH) then
        return false,0
    end
    spot.locked=not spot.locked
    if spot.locked and not s.credited[spot_id] then
        s.credited[spot_id]=true
        return true,Veil.LOCK_GAIN
    end
    return true,0
end

function Veil.cloud(s,phase,players,positions,id,charge)
    if s.audited then
        if not permitted(phase,players,positions,id,"Poisoner") then return false end
        local p=positions[id]
        for _,cloud in ipairs(s.clouds) do
            if cloud.owner==id and not cloud.armed then
                if (charge or 0)<2 then return false end
                cloud.armed,cloud.remaining=true,Veil.AUDITED_CLOUD_SECONDS
                return true,cloud.id,2
            end
        end
        if #s.clouds>=Veil.CLOUD_LIMIT then return false end
        s.next_cloud=s.next_cloud+1
        s.clouds[#s.clouds+1]={id=s.next_cloud,x=p.x,z=p.z,radius=Veil.CLOUD_RADIUS,owner=id}
        return true,s.next_cloud,0
    end
    local casts=s.casts[id] or 0
    if not permitted(phase,players,positions,id,"Poisoner")
        or casts>=Veil.CLOUDS_PER_NIGHT or #s.clouds>=Veil.CLOUD_LIMIT then return false end
    local pos=positions[id]
    s.next_cloud=s.next_cloud+1
    local cloud={id=s.next_cloud,x=pos.x,z=pos.z,radius=Veil.CLOUD_RADIUS,remaining=Veil.CLOUD_SECONDS}
    s.clouds[#s.clouds+1]=cloud
    s.casts[id]=casts+1
    return true,cloud.id
end

function Veil.clean(s,phase,players,positions,id,kind,target_id)
    if not permitted(phase,players,positions,id,"Janitor") then return false end
    local actor=positions[id]
    if kind=="spot" then
        local spot=s.spots[target_id]
        if spot and spot.locked and near(actor,spot,Veil.REACH) then
            spot.locked=false
            return true
        end
    elseif kind=="cloud" then
        for index,cloud in ipairs(s.clouds) do
            if cloud.id==target_id and near(actor,cloud,Veil.REACH) then
                table.remove(s.clouds,index)
                return true
            end
        end
    end
    return false
end

function Veil.doctor(s,phase,players,positions,id,target_id)
    local target=players[target_id]
    if not permitted(phase,players,positions,id,"Doctor") or not living(target)
        or id==target_id or s.downed[target_id] or not near(positions[id],positions[target_id],Veil.REACH) then
        return false
    end
    if not s.exposure[target_id] and not s.fear[target_id] then return false end
    s.exposure[target_id],s.fear[target_id]=nil,nil
    return true
end

-- Exposure accrues once per simulation slice; overlapping clouds do not stack.
-- A downed event is emitted exactly once and the authority resolves its outcome.
function Veil.tick(s,phase,players,positions,dt)
    local downed={}
    if phase~="night" or not finite(dt) or dt<=0 then return downed end
    dt=math.min(dt,.25)
    for id,p in ipairs(players) do
        if living(p) and (s.audited or p.role~="Poisoner") and not s.downed[id] then
            local exposure=s.exposure[id] or 0
            local covered=0
            for _,cloud in ipairs(s.clouds) do
                if (not s.audited or cloud.armed) and near(positions[id],cloud,cloud.radius) then
                    covered=math.max(covered,math.min(cloud.remaining,dt))
                end
            end
            local gain=s.audited and Veil.EXPOSURE_LIMIT/Veil.AUDITED_EXPOSURE_SECONDS or Veil.EXPOSURE_GAIN
            local decay=s.audited and 0 or Veil.EXPOSURE_DECAY
            exposure=math.max(0,math.min(Veil.EXPOSURE_LIMIT,exposure+gain*covered-decay*(dt-covered)))
            s.exposure[id]=exposure>0 and exposure or nil
            if exposure>=Veil.EXPOSURE_LIMIT-1e-7 then
                s.downed[id]=true
                downed[#downed+1]=id
            end
        end
    end
    for i=#s.clouds,1,-1 do
        local cloud=s.clouds[i]
        if cloud.remaining then
            cloud.remaining=cloud.remaining-dt
            if cloud.remaining<=0 then table.remove(s.clouds,i) end
        end
    end
    return downed
end

-- Host-internal snapshot. Callers project private exposure/fear per-viewer.
function Veil.snapshot(s)
    local out={spots={},clouds={},exposure={},fear={}}
    for i,p in ipairs(s.ordered) do out.spots[i]={id=p.id,x=p.x,z=p.z,locked=p.locked} end
    for i,c in ipairs(s.clouds) do
        out.clouds[i]={id=c.id,x=c.x,z=c.z,radius=c.radius,remaining=c.remaining,armed=c.armed}
    end
    for id,v in pairs(s.exposure) do out.exposure[id]=v end
    for id,v in pairs(s.fear) do out.fear[id]=v end
    return out
end
return Veil
