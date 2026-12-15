-- Night evidence retained by the host. The field projection is deliberately
-- visual-only; death causes and real names are released only after a report.
local Bodies={RANGE=2.3}

function Bodies.new()
    return {bodies={},by_victim={},next_id=1}
end

local function finite(v)
    return type(v)=="number" and v==v and math.abs(v)<math.huge
end

local function location(x,z)
    local ns=z < -2 and "North" or (z > 2 and "South" or nil)
    local ew=x < -2 and "west" or (x > 2 and "east" or nil)
    if ns and ew then return ns..ew end
    if ew then return ew:sub(1,1):upper()..ew:sub(2) end
    return ns or "Center"
end

local function valid_position(p)
    return p and finite(p.x) and finite(p.z)
end

function Bodies.record(s,day,id,players,position,cause,label)
    if not id or s.by_victim[id] or not players[id] or players[id].alive~=false
        or not finite(day) or not valid_position(position) then return false end
    local token=s.next_id
    s.next_id=token+1
    s.by_victim[id]=token
    s.bodies[token]={
        id=token, victim_id=id, day=day, x=position.x, z=position.z, victim=players[id].name,
        cause=type(cause)=="string" and cause or "Unknown",
        location=type(label)=="string" and label or location(position.x,position.z),
    }
    return token
end

local function pair(positions,reporter,corpse)
    local from=positions[reporter]
    if not valid_position(from) or not valid_position(corpse) then return nil end
    return {from,corpse}
end

function Bodies.report(s,phase,day,reporter,body_id,players,positions,field)
    local witness, corpse=players[reporter],s.bodies[body_id]
    if phase~="night" or (corpse and reporter==corpse.victim_id) or not witness or not witness.alive
        or witness.downed or witness.isolated or not corpse or corpse.day~=day or corpse.reporter then
        return false
    end
    local view=pair(positions,reporter,corpse)
    if not view or not field.reachable(view,1,2,Bodies.RANGE) then return false end
    corpse.reporter=witness.name
    corpse.reporter_id=reporter
    return true
end

function Bodies.public_field(s,day)
    local out={}
    for id, c in pairs(s.bodies) do
        if c.day==day then out[#out+1]={id=id,x=c.x,z=c.z,reported=c.reporter_id~=nil} end
    end
    table.sort(out,function(a,b) return a.id<b.id end)
    return out
end

function Bodies.aim_view(bodies,reporter,positions,field,range)
    local pos=positions[reporter]
    if not valid_position(pos) or not finite(pos.yaw) then return nil end
    local viable={{alive=true}}
    local points={pos}
    local ids={}
    for _,c in ipairs(bodies or {}) do
        if not c.reported and valid_position(c) then
            points[#points+1]=c
            ids[#points]=c.id
            viable[#points]={alive=true}
        end
    end
    local index=field.aim(points,viable,1,range or Bodies.RANGE)
    return ids[index]
end

function Bodies.aim(s,day,reporter,positions,field,range)
    return Bodies.aim_view(Bodies.public_field(s,day),reporter,positions,field,range)
end

function Bodies.dawn(s,day)
    local out={reports={},missing=0}
    for _,c in pairs(s.bodies) do
        if c.day==day then
            if c.reporter_id then
                out.reports[#out.reports+1]={id=c.id,victim=c.victim,reporter=c.reporter,
                    cause=c.cause,location=c.location}
            else out.missing=out.missing+1 end
        end
    end
    table.sort(out.reports,function(a,b) return a.id<b.id end)
    local notes={}
    for _,r in ipairs(out.reports) do
        notes[#notes+1]=r.reporter.." found "..r.victim.." ("..r.cause..", "..r.location..")."
    end
    if out.missing>0 then
        notes[#notes+1]=out.missing..(out.missing==1 and " body was not found." or " bodies were not found.")
    end
    if #notes==0 then notes[1]="No bodies were found." end
    out.summary=table.concat(notes," ")
    return out
end
return Bodies
