-- Doors swing; lockers and closets hide one guest each. Closets are the wider
-- walk-in wardrobes and give a slightly larger collider.
local W={RANGE=2.1,LOCK_COOLDOWN=3,MAX=6,KINDS={door=true,locker=true,closet=true},
    HIDEABLE={locker=true,closet=true}}
local function finite(v) return type(v)=="number" and v==v and math.abs(v)<math.huge end
local function point(p) return type(p)=="table" and finite(p.x) and finite(p.z) end

function W.new(layout)
    local s={objects={}, occupants={}, hiding={}, last_lock={}}
    for _,o in ipairs(layout or {}) do
        if point(o) and finite(o.id) and o.id==math.floor(o.id) and o.id>=1 and o.id<=W.MAX
            and W.KINDS[o.kind] and not s.objects[o.id] then
            s.objects[o.id]={id=o.id,kind=o.kind,x=o.x,z=o.z,
                yaw=finite(o.yaw) and o.yaw or 0,open=o.open==true and o.kind=="door",locked=false}
        end
    end
    return s
end

function W.hiding(s,id) return s.hiding[id] end

function W.release(s,id)
    local o=s.hiding[id]
    if not o then return false end
    s.hiding[id],s.occupants[o.id]=nil,nil
    return true
end

function W.private(s,id)
    local o=s.hiding[id]
    if o then return {id=o.id,kind=o.kind,x=o.x,z=o.z,yaw=o.yaw,locked=o.locked} end
end

function W.snapshot(s)
    if not s.rows then
        local rows={}
        for id=1,W.MAX do
            local o=s.objects[id]
            if o then rows[#rows+1]={id=id,kind=o.kind,x=o.x,z=o.z,yaw=o.yaw,
                open=o.open,locked=o.locked} end
        end
        s.rows=rows
    end
    return s.rows
end

local EXTENTS={door={0.65,0.09},locker={0.40,0.32},closet={0.58,0.42}}
local function box(o)
    local e=EXTENTS[o.kind]
    return {id=o.id,x=o.x,z=o.z,c=math.cos(o.yaw),s=math.sin(o.yaw),u=e[1],v=e[2]}
end

local cached_rows,cached_boxes
function W.boxes(rows)
    if rows==cached_rows and cached_boxes then return cached_boxes end
    local out={}
    for _,o in ipairs(rows or {}) do
        local b=box(o)
        if o.kind~="door" or not o.open then out[#out+1]=b end
        if o.kind=="door" then
            for _, offset in ipairs({-1.30,1.30}) do
                out[#out+1]={id=o.id,x=o.x+b.c*offset,z=o.z+b.s*offset,
                    c=b.c,s=b.s,u=0.60,v=0.07}
            end
        end
    end
    cached_rows,cached_boxes=rows,out
    return out
end

local function local_coords(b,p)
    local x,z=p.x-b.x,p.z-b.z
    return x*b.c+z*b.s,-x*b.s+z*b.c
end

local function slab(a,d,r,lo,hi)
    if math.abs(d)<1e-9 then
        if math.abs(a)>r then return nil end
        return lo,hi
    end
    local p,q=(-r-a)/d,(r-a)/d
    if p>q then p,q=q,p end
    lo,hi=math.max(lo,p),math.min(hi,q)
    if lo<=hi then return lo,hi end
end

local function hit(b,a,p,pad,leave)
    local x,z=local_coords(b,a)
    local u,v=local_coords(b,p)
    local rx,rz=b.u+pad,b.v+pad
    if leave and math.abs(x)<=rx and math.abs(z)<=rz then
        -- A correction or spawn can put a player inside an expanded collider.
        -- Let them move toward the nearest way out, not farther into it.
        local dx,dz=rx-math.abs(x),rz-math.abs(z)
        if math.min(rx-math.abs(u),rz-math.abs(v))<math.min(dx,dz) then return nil end
        return 0
    end
    local lo,hi=slab(x,u-x,rx,0,1)
    if lo then return slab(z,v-z,rz,lo,hi) end
end

function W.clear_line(rows,from,to,ignored_id)
    if not point(from) or not point(to) then return false end
    for _,b in ipairs(W.boxes(rows)) do
        if b.id~=ignored_id and hit(b,from,to,0,false) then return false end
    end
    return true
end

function W.block_move(previous,position,rows)
    if not point(previous) or not point(position) then return position end
    local nearest=1
    for _,b in ipairs(W.boxes(rows)) do
        local t=hit(b,previous,position,0.28,true)
        if t then nearest=math.min(nearest,math.max(0,t-0.001)) end
    end
    position.x=previous.x+(position.x-previous.x)*nearest
    position.z=previous.z+(position.z-previous.z)*nearest
    return position
end

function W.aim(rows,pose,field,range)
    if not point(pose) or not finite(pose.yaw) then return nil end
    range=math.min(range or W.RANGE,W.RANGE)
    local best,near
    for _,o in ipairs(rows or {}) do
        local dx,dz=o.x-pose.x,o.z-pose.z
        local distance=math.sqrt(dx*dx+dz*dz)
        if distance<=range and (not near or distance<near)
            and W.clear_line(rows,pose,o,o.id)
            and field.aim({pose,o},{{alive=true},{alive=true}},1,range)==2 then
            best,near=o.id,distance
        end
    end
    return best,near
end

local function door_clear(o,players,poses)
    local b=box(o)
    for id,p in ipairs(players) do
        if p.alive and point(poses[id]) then
            local u,v=local_coords(b,poses[id])
            if math.abs(u)<=b.u+0.30 and math.abs(v)<=b.v+0.30 then return false end
        end
    end
    return true
end

function W.interact(s,kind,actor,players,poses,field,id,opts)
    opts=opts or {}
    local p=players[actor]
    if not p or not p.alive or p.downed or p.isolated then return false end
    local hiding=s.hiding[actor]
    if hiding then
        if kind~="use" or (id~=nil and id~=hiding.id) then return false end
        if hiding.locked then return false,"locked" end
        W.release(s,actor)
        return true,{x=hiding.x,z=hiding.z,verb="exit"}
    end
    local o=s.objects[id]
    if opts.blinded or not o or W.aim(W.snapshot(s),poses[actor],field)~=id then return false end
    local verb,first
    if kind=="use" and not o.locked then
        if W.HIDEABLE[o.kind] then
            if s.occupants[id] then return false end
            s.occupants[id],s.hiding[actor]=actor,o
            verb="hide"
        else
            if o.open and not door_clear(o,players,poses) then return false end
            o.open=not o.open
            verb=o.open and "open" or "close"
        end
    elseif kind=="lock" and p.role=="Saboteur" and opts.phase=="night" and finite(opts.day) then
        if o.locked or (o.kind=="door" and o.open and not door_clear(o,players,poses)) then
            return false
        end
        local last=s.last_lock[actor]
        if finite(opts.now) and last and last.day==opts.day and opts.now-last.at<W.LOCK_COOLDOWN then
            return false,"cooldown"
        end
        if finite(opts.now) then s.last_lock[actor]={day=opts.day,at=opts.now} end
        o.locked,o.open=true,false
        first=o.lock_day~=opts.day
        o.lock_day=opts.day
        verb="lock"
    elseif kind=="clean" and p.role=="Janitor" and opts.phase=="night" and o.locked then
        o.locked=false
        verb="clean"
    else
        return false
    end
    if verb~="hide" then s.rows=nil end
    return true,{x=o.x,z=o.z,kind=o.kind,verb=verb,first_lock=first}
end
return W
