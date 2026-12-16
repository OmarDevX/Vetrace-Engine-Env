-- Host-only forensic records. Never serialize the ledger or its raw body input.
local F={RANGE=2.5, WINDUP=1.25, LIMIT=3, PRINT_TTL=45, MAX_PRINTS=72,
    SOURCES={object=true,ability=true}}

local function finite(v) return type(v)=="number" and v==v and math.abs(v)<math.huge end
local function point(p) return type(p)=="table" and finite(p.x) and finite(p.z) end

function F.new()
    return {prints={}, next_print=1, readers={}}
end

local function prune(s,day,now)
    for id,p in pairs(s.prints) do
        if p.day~=day or now-p.at>F.PRINT_TTL then s.prints[id]=nil end
    end
end

-- Call only on a successful, approved interaction, with host position and time.
function F.touch(s,day,now,players,id,position,source)
    local who=players[id]
    if not F.SOURCES[source] or not who or not who.alive or who.downed or who.isolated
        or not point(position) or not finite(now) or not finite(day) then return nil end
    prune(s,day,now)
    local token=s.next_print
    s.next_print=token+1
    s.prints[token]={id=token,day=day,at=now,x=position.x,z=position.z,visitor=who.name}
    s.prints[token-F.MAX_PRINTS]=nil
    return token
end

function F.markers(s,day,now)
    local out={}
    for id,p in pairs(s.prints) do
        if p.day==day and now>=p.at and now-p.at<=F.PRINT_TTL then
            out[#out+1]={id=id,x=p.x,z=p.z}
        end
    end
    table.sort(out,function(a,b) return a.id<b.id end)
    return out
end

function F.aim_view(kind,markers,position,field)
    if (kind~="body" and kind~="print") or not point(position) or not finite(position.yaw) then return nil end
    local points,viable={{x=position.x,z=position.z,yaw=position.yaw}},{{alive=true}}
    local ids={}
    for _, p in ipairs(markers or {}) do
        if point(p) then
            points[#points+1]=p
            viable[#points]={alive=true}
            ids[#points]=p.id
        end
    end
    return ids[field.aim(points,viable,1,F.RANGE)]
end

local function can_scan(ctx,id)
    local who=ctx.players[id]
    return ctx.phase=="night" and finite(ctx.day) and finite(ctx.now) and who
        and who.role=="Detective" and who.alive and not who.downed and not who.isolated
        and ctx.vision and ctx.vision[id]==true
end

local function aimed(ctx,id,target,kind)
    return target and target.day==ctx.day
        and F.aim_view(kind,{target},ctx.positions[id],ctx.field)==target.id
end

local function target(s,ctx,kind,token)
    if kind=="body" then return ctx.bodies and ctx.bodies.bodies[token] end
    if kind=="print" then
        local p=s.prints[token]
        if p and ctx.now>=p.at and ctx.now-p.at<=F.PRINT_TTL then return p end
    end
end

function F.begin(s,ctx,id,kind,token)
    if not can_scan(ctx,id) or not finite(token) or not aimed(ctx,id,target(s,ctx,kind,token),kind) then
        return false
    end
    local reader=s.readers[id]
    if not reader or reader.day~=ctx.day then
        reader={day=ctx.day,used=0,scanned={}}
        s.readers[id]=reader
    end
    if reader.pending or reader.used>=F.LIMIT then return false end
    local key=kind..":"..token
    if reader.scanned[key] then return false end
    reader.pending={kind=kind,id=token,at=ctx.now,key=key}
    return true
end

function F.tick(s,ctx)
    for id,reader in pairs(s.readers) do
        if reader.day~=ctx.day then
            s.readers[id]=nil
        else
            local p=reader.pending
            if p then
                local record=can_scan(ctx,id) and target(s,ctx,p.kind,p.id)
                if not record or ctx.now<p.at or not aimed(ctx,id,record,p.kind) then
                    reader.pending=nil
                elseif ctx.now-p.at>=F.WINDUP then
                    reader.pending=nil
                    reader.scanned[p.key]=true
                    reader.used=reader.used+1
                    if p.kind=="body" then
                        reader.latest={kind="body",victim=record.victim,cause=record.cause,order=record.id}
                    else
                        reader.latest={kind="print",visitor=record.visitor,age=math.floor(ctx.now-record.at)}
                    end
                end
            end
        end
    end
end

-- Host projects this for the specific authenticated viewer only.
function F.private_view(s,day,id)
    local r=s.readers[id]
    if not r or r.day~=day then return nil end
    local out={pending=r.pending~=nil,remaining=F.LIMIT-r.used}
    if r.latest then
        out.latest={}
        for k,v in pairs(r.latest) do out.latest[k]=v end
    end
    return out
end
return F
