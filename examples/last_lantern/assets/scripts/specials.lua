-- Host-only rules adapter. Positions and private role state are never accepted
-- from a client; clients can only request a power.
local Specials = {}

function Specials.new(mods, map_id, players, rng, allowed)
    return { mods=mods, extra=mods.extra.new(players,{rng=rng,guess_roles=allowed}),
        field=mods.field.new(map_id,mods.veil~=nil), mirage=mods.mirage.new(mods.veil~=nil),veil=mods.veil and mods.veil.new(players), rng=rng, corruption=0, poison_out={} }
end

function Specials.night(s, players, day)
    s.mods.field.reset_night(s.field)
    s.mods.extra.night(s.extra,players,day)
    if s.veil then s.mods.veil.night(s.veil,players,day) end
end

local function dist(a,b)
    return (a.x-b.x)^2+(a.z-b.z)^2
end

function Specials.nearby(spots, p, only_locked)
    local best, d=nil, 2.2^2
    for _,spot in ipairs(spots or {}) do
        local n=dist(p,spot)
        if n<=d and (not only_locked or spot.locked) then best,d=spot,n end
    end
    return best,d
end

function Specials.adjust(s, delta)
    s.corruption=math.max(0,math.min(100,s.corruption+(delta or 0)))
end

function Specials.sync(s,players)
    if s.veil then s.mods.veil.sync(s.veil,players) end
end

function Specials.chat(s,players,id,phase,text,now)
    Specials.sync(s,players)
    return s.veil and s.mods.veil.speak(s.veil,players,id,phase,text,now) or false
end

function Specials.intent(s,players,positions,id,phase,msg,reach,original_phase)
    local actor=players[id]
    if not actor or not actor.alive then return false end
    if msg.action=="guess" and actor.role=="Harbinger" then
        if s.veil then
            if original_phase~="discussion" or s.veil.guessed[id] or (s.veil.charges[id] or 0)<3 then return false end
            s.extra.energy[id]=s.veil.charges[id]
        end
        local result=s.mods.extra.guess(s.extra,players,phase,id,msg.target,msg.role)
        if not result then return false end
        if s.veil then
            s.mods.veil.spend(s.veil,id,3)
            s.veil.guessed[id]=true
        end
        Specials.adjust(s,result.corruption_delta)
        return true,result
    end
    if phase~="night" or s.mods.mirage.suppressed(s.mirage,id) then return false end
    local role=actor.role
    if msg.action=="hazard" and role=="Poisoner" then
        local ok,cloud,cost=s.mods.field.cloud(s.field,phase,players,positions,id,s.veil and s.veil.charges[id])
        if ok and s.veil and (cost or 0)>0 then s.mods.veil.spend(s.veil,id,cost) end
        local touched
        if ok then
            for _,item in ipairs(s.field.clouds) do if item.id==cloud then touched=item; break end end
        end
        return ok,cloud,touched
    elseif msg.action=="hazard" and (role=="Saboteur" or role=="Janitor") then
        local props=s.mods.field.snapshot(s.field)
        local spot,ds=nil,math.huge
        if not msg.only_cloud then spot,ds=Specials.nearby(props.spots,positions[id],role=="Janitor") end
        if role=="Saboteur" then
            if not spot then return false end
            local ok,gain=s.mods.field.lock(s.field,phase,players,positions,id,spot.id,s.corruption)
            if ok then Specials.adjust(s,gain) end
            return ok,nil,spot
        end
        local cloud,dc=Specials.nearby(props.clouds,positions[id])
        local touched,kind=cloud and dc<=ds and cloud or spot,cloud and dc<=ds and "cloud" or "spot"
        if touched then
            local ok=s.mods.field.clean(s.field,phase,players,positions,id,kind,touched.id)
            return ok,nil,touched
        end
        return false
    elseif msg.action=="card" and role=="Mirage" and reach then
        local ok,delta=s.mods.mirage.cast(s.mirage,id,msg.target,players,positions,s.rng)
        if ok then Specials.adjust(s,delta) end
        return ok
    elseif msg.action=="revive" and role=="Doctor" and reach then
        local first=s.mods.field.doctor(s.field,phase,players,positions,id,msg.target)
        local second=s.mods.mirage.cleanse(s.mirage,msg.target)
        return first or second
    end
    return false
end

function Specials.tick(s,phase,players,positions,dt)
    s.mods.mirage.tick(s.mirage,dt)
    local down=s.mods.field.tick(s.field,phase,players,positions,dt)
    for _,id in ipairs(down) do
        s.poison_out[#s.poison_out+1]=id
        if not s.veil then Specials.adjust(s,20) end
    end
    return down
end

function Specials.finish_night(s,players,day)
    if s.veil and s.credited_night~=day then
        s.credited_night=day
        Specials.adjust(s,s.mods.mirage.corruption(s.mirage,players))
    end
end

function Specials.perception(s,players,id)
    return s.mods.mirage.perception(s.mirage,players,id)
end

function Specials.scramble(s,text,tier,seed)
    return s.mods.mirage.scramble(text,tier,seed)
end

function Specials.speed(s,id)
    return s.mods.mirage.speed(s.mirage,id)
end

function Specials.intercept(s,players,target)
    return s.mods.extra.intercept(s.extra,players,target)
end

function Specials.suppressed(s,id)
    return s.mods.mirage.suppressed(s.mirage,id)
end

function Specials.view(s,players,id,ended)
    Specials.sync(s,players)
    local v=s.mods.extra.private_view(s.extra,players,id) or {}
    if s.veil then
        local f=s.mods.veil.view(s.veil,players,id)
        if f then
            v.awakened,v.charges,v.members,v.chat=f.awakened,f.charges,f.members,f.chat
            if players[id].role=="Harbinger" then v.energy=v.charges end
        end
    end
    v.won=s.mods.extra.personal_win(s.extra,players,id,ended)
    v.fear=s.mods.mirage.view(s.mirage,id)
    v.exposure=s.field.exposure[id]
    return v
end

function Specials.field_view(s)
    local v=s.mods.field.snapshot(s.field)
    return {spots=v.spots,clouds=v.clouds}
end
return Specials
