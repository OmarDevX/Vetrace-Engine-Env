-- Local tuning; only public() output is sent to clients.
local Banana={COOLDOWN=8,SLOW_TIME=2,SLOW_MULTIPLIER=.55,LIMIT=4,TTL=35,STEP_RADIUS=.58,CLEAN_RANGE=2.1}
local function finite(n)
    return type(n)=="number" and n==n and math.abs(n)<math.huge
end
local function active(players,id)
    local p=players[id]
    return p and p.alive and not p.downed and not p.isolated
end
local function position(positions,id)
    local p=positions[id]
    if p and finite(p.x) and finite(p.z) then return p end
end
local function distance(a,b)
    return (a.x-b.x)^2+(a.z-b.z)^2
end

function Banana.new()
    return {peels={},dropped={},slows={},serial=0,slip_serial=0}
end

local function expire(s,now)
    for i=#s.peels,1,-1 do
        if s.peels[i].expires<=now then table.remove(s.peels,i) end
    end
end

function Banana.drop(s,players,id,positions,now)
    if not finite(now) or not active(players,id) or players[id].role~="Saboteur" then return false end
    local pos=position(positions,id)
    if not pos or (s.dropped[id] and now-s.dropped[id]<Banana.COOLDOWN) then return false end
    expire(s,now)
    if #s.peels>=Banana.LIMIT then return false end
    s.serial=s.serial+1
    s.dropped[id]=now
    s.peels[#s.peels+1]={id=s.serial,owner=id,x=pos.x,z=pos.z,expires=now+Banana.TTL}
    return true
end

function Banana.clean(s,players,id,positions,field,now)
    if not finite(now) or not active(players,id) or players[id].role~="Janitor" then return false end
    local pos=position(positions,id)
    if not pos or not field or type(field.reachable)~="function" then return false end
    expire(s,now)
    local best,dist=nil,Banana.CLEAN_RANGE^2
    for i,p in ipairs(s.peels) do
        local d=distance(pos,p)
        if d<=dist and field.reachable({pos,p},1,2,Banana.CLEAN_RANGE) then best,dist=i,d end
    end
    if not best then return false end
    local p=table.remove(s.peels,best)
    return true,{x=p.x,z=p.z}
end

function Banana.tick(s,players,positions,now)
    if not finite(now) then return end
    expire(s,now)
    for id,slip in pairs(s.slows) do
        if slip.until_time<=now or not active(players,id) then s.slows[id]=nil end
    end
    for i=#s.peels,1,-1 do
        local peel=s.peels[i]
        for id in ipairs(players) do
            local pos=position(positions,id)
            if id~=peel.owner and not s.slows[id] and active(players,id) and pos
                and distance(pos,peel)<=Banana.STEP_RADIUS^2 then
                s.slip_serial=s.slip_serial+1
                s.slows[id]={until_time=now+Banana.SLOW_TIME,sequence=s.slip_serial}
                table.remove(s.peels,i)
                break
            end
        end
    end
end

function Banana.slip(s,id,now)
    local info=s.slows[id]
    if info and finite(now) and now<info.until_time then return true,info.sequence end
    return false
end

function Banana.speed(s,id,now)
    return Banana.slip(s,id,now) and Banana.SLOW_MULTIPLIER or 1
end

function Banana.public(s,now)
    local out={}
    if not finite(now) then return out end
    for _,p in ipairs(s.peels) do
        if now<p.expires then out[#out+1]={id=p.id,x=p.x,z=p.z} end
    end
    return out
end

return Banana
