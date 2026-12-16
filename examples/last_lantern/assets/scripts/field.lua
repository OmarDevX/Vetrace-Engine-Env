-- Ground-plane simulation. Yaw 0 faces -Z. Map geometry is also used by the scene.
local watch_room = {
    bounds = {min_x=-9, max_x=9, min_z=-10, max_z=8},
    obstacles = {
        {name="table", min_x=-1.73, max_x=1.73, min_z=-2.13, max_z=2.13},
        {name="west pillar", min_x=-5.1, max_x=-4.25, min_z=-4.65, max_z=-3.8},
        {name="east pillar", min_x=4.25, max_x=5.1, min_z=-4.65, max_z=-3.8},
    },
    radius = .28,
    speed = 3.8,
}

local watch_patrol = {
    {x=-3.5,z=-3}, {x=3.5,z=-3}, {x=3.5,z=3.7}, {x=-3.5,z=3.7},
    {x=-7,z=.5}, {x=-6.8,z=-6.9}, {x=0,z=-7.7}, {x=6.9,z=-6.9},
    {x=7,z=.6}, {x=5.8,z=5.2}, {x=-5.8,z=5.2},
}

local signal_yard = {
    bounds = {min_x=-12, max_x=12, min_z=-12, max_z=10},
    obstacles = {
        {name="Relay island", min_x=-1.5,max_x=1.5,min_z=-1.9,max_z=1.9},
        {name="West generator", min_x=-8.9,max_x=-5.5,min_z=-6.5,max_z=-3.8},
        {name="East signal house", min_x=5.5,max_x=9.2,min_z=-7.8,max_z=-4.6},
        {name="Cargo shelter", min_x=6.4,max_x=9.2,min_z=3.4,max_z=6.6},
    },
    radius=.28, speed=3.8,
}
local signal_patrol = {
    {x=-3,z=-3.2},{x=3,z=-3.2},{x=3,z=3.3},{x=-3,z=3.3},
    {x=-9.8,z=-2.8},{x=-9.8,z=-7.8},{x=-4.5,z=-8.7},{x=0,z=-10},
    {x=10,z=-8.8},{x=10,z=-3.5},{x=10,z=2.5},{x=10,z=7.5},
    {x=5.3,z=7.5},{x=-5,z=7.3},
}

local function build(Field, patrol)
    local function clamp(n, low, high)
        return math.min(high, math.max(low, n))
    end

    local function clear(x, z)
        local b, r = Field.bounds, Field.radius
        if x < b.min_x+r or x > b.max_x-r or z < b.min_z+r or z > b.max_z-r then
            return false
        end
        for _, a in ipairs(Field.obstacles) do
            local dx = x - clamp(x, a.min_x, a.max_x)
            local dz = z - clamp(z, a.min_z, a.max_z)
            if dx*dx+dz*dz < r*r then return false end
        end
        return true
    end

    local function translate(pos, dx, dz)
        local steps = math.max(1, math.ceil(math.max(math.abs(dx), math.abs(dz)) / .14))
        dx, dz = dx/steps, dz/steps
        for _ = 1, steps do
            if clear(pos.x+dx, pos.z) then pos.x = pos.x+dx end
            if clear(pos.x, pos.z+dz) then pos.z = pos.z+dz end
        end
    end

    function Field.spawn(seats)
        local out = {}
        for id, seat in ipairs(seats) do
            local x, z = seat.x or seat[1], seat.z or seat[2]
            local dx = (Field.seat_focus and Field.seat_focus.x or 0)-x
            local dz = z-(Field.seat_focus and Field.seat_focus.z or 0)
            if Field.face_outward then
                -- Facing away from the table: start a step out, past the
                -- chair back, instead of looking into it.
                dx,dz=-dx,-dz
                local len=math.sqrt(dx*dx+dz*dz)
                local step=Field.spawn_step or 1
                for _,k in ipairs({1,.5}) do
                    local nx,nz=x+dx/len*step*k,z-dz/len*step*k
                    if len>0 and (not Field.walkable or Field.walkable(nx,nz)) then x,z=nx,nz break end
                end
            end
            out[id] = {x=x,z=z,yaw=math.atan(dx,dz)}
        end
        return out
    end

    function Field.move(pos, forward, strafe, dt)
        local norm = math.max(1, math.sqrt(forward*forward+strafe*strafe))
        local dist = Field.speed * clamp(dt, 0, .25) / norm
        local s, c = math.sin(pos.yaw), math.cos(pos.yaw)
        translate(pos, dist*(forward*s+strafe*c), dist*(-forward*c+strafe*s))
    end

    local function clip(lo, hi, origin, delta, min, max)
        if delta == 0 then
            if origin < min or origin > max then return nil end
            return lo, hi
        end
        local a, b = (min-origin)/delta, (max-origin)/delta
        if a > b then a, b = b, a end
        lo, hi = math.max(lo,a), math.min(hi,b)
        if lo <= hi then return lo, hi end
    end

    local function visible(from, to, padding)
        local dx, dz = to.x-from.x, to.z-from.z
        for _, a in ipairs(Field.obstacles) do
            if padding>0 or a.sight~=false then
                local lo, hi = clip(0,1,from.x,dx,a.min_x-padding,a.max_x+padding)
                if lo and clip(lo,hi,from.z,dz,a.min_z-padding,a.max_z+padding) then return false end
            end
        end
        return true
    end

    function Field.walkable(x,z) return clear(x,z) end

    -- Shorten the cone on solid map geometry. This is a cheap ground-plane
    -- obstruction check, not a realtime shadow map for every handheld light.
    function Field.light_reach(x,z,dx,dz,distance)
        if math.abs(dx)+math.abs(dz)<1e-5 then return distance end
        local nearest=distance
        for _,wall in ipairs(Field.obstacles) do
            if wall.sight~=false then
                local lo,hi=clip(0,nearest,x,dx,wall.min_x,wall.max_x)
                if lo then lo=clip(lo,hi,z,dz,wall.min_z,wall.max_z) end
                if lo and lo>.02 and lo<nearest then nearest=lo end
            end
        end
        return math.min(distance,nearest+.85)
    end

    function Field.restrict_gates(previous,p,spots)
        for _,spot in ipairs(spots or {}) do
            if spot.locked then
                local x,z=p.x-spot.x,p.z-spot.z
                local px,pz=previous.x-spot.x,previous.z-spot.z
                if x*x+z*z<.78^2 and x*x+z*z<px*px+pz*pz then
                    p.x,p.z=previous.x,previous.z
                    return
                end
            end
        end
    end

    function Field.location(x,z)
        for _,area in ipairs(Field.zones or {}) do
            if x>=area.min_x and x<=area.max_x and z>=area.min_z and z<=area.max_z then return area.name end
        end
        return nil
    end

    function Field.reachable(positions, from_id, to_id, range)
        local from, to = positions[from_id], positions[to_id]
        if not from or not to or from_id == to_id or range < 0 then return false end
        local dx, dz = to.x-from.x, to.z-from.z
        return dx*dx+dz*dz <= range*range and visible(from,to,0)
    end

    function Field.aim(positions, players, id, range)
        local from = positions[id]
        if not from or not players[id] or not players[id].alive or range < 0 then return nil end
        local s, c, best, distance = math.sin(from.yaw), math.cos(from.yaw), nil, range*range
        for i, to in ipairs(positions) do
            if i ~= id and players[i] and players[i].alive then
                local dx, dz = to.x-from.x, to.z-from.z
                local d = dx*dx+dz*dz
                if d > 0 and d <= distance and (not best or d < distance)
                    and (dx*s-dz*c) >= .94*math.sqrt(d) and visible(from,to,0) then
                    best, distance = i, d
                end
            end
        end
        return best
    end

    local function route(from, goal)
        if visible(from,goal,Field.radius) then return goal end
        local nearest, score
        for _, node in ipairs(patrol) do
            if visible(from,node,Field.radius) and visible(node,goal,Field.radius) then
                local dx, dz = from.x-node.x, from.z-node.z
                local gx, gz = goal.x-node.x, goal.z-node.z
                local cost = math.sqrt(dx*dx+dz*dz)+math.sqrt(gx*gx+gz*gz)
                if not score or cost < score then nearest, score = node, cost end
            end
        end
        if nearest then return nearest end
        -- Opposite corners can require two waypoints around the table.
        for _, node in ipairs(patrol) do
            if visible(from,node,Field.radius) then
                for _, via in ipairs(patrol) do
                    if via ~= node and visible(node,via,Field.radius) and visible(via,goal,Field.radius) then
                        local dx, dz = from.x-node.x, from.z-node.z
                        local mx, mz = node.x-via.x, node.z-via.z
                        local gx, gz = via.x-goal.x, via.z-goal.z
                        local cost = math.sqrt(dx*dx+dz*dz)+math.sqrt(mx*mx+mz*mz)+math.sqrt(gx*gx+gz*gz)
                        if not score or cost < score then nearest, score = node, cost end
                    end
                end
            end
        end
        return nearest or goal
    end

    function Field.bot_step(positions, players, dt, elapsed, maf_id, emp_active, memory, humans)
        for id = 2, #positions do
            local pos = positions[id]
            if players[id] and players[id].alive and not (humans and humans[id]) then
                local goal, chase = nil, id == maf_id
                if chase then
                    local best
                    for i, other in ipairs(positions) do
                        if i ~= id and players[i] and players[i].alive and players[i].role~="Mafia" and players[i].role~="Witch" then
                            local dx, dz = other.x-pos.x, other.z-pos.z
                            local d = dx*dx+dz*dz
                            if not best or d < best then goal, best = other, d end
                        end
                    end
                end
                local path
                if Field.zones and memory then
                    path=memory[id] or {index=1+(id*5)%#patrol}
                    memory[id]=path
                    if not goal then
                        local next_goal=patrol[path.index]
                        local dx,dz=next_goal.x-pos.x,next_goal.z-pos.z
                        if dx*dx+dz*dz<.36 then path.index=1+(path.index+6)%#patrol end
                        goal=patrol[path.index]
                    end
                else
                    goal = goal or patrol[1+(math.floor(elapsed/6)+id*2)%#patrol]
                end
                local waypoint
                if path then
                    local dx,dz=goal.x-(path.goal_x or 1000),goal.z-(path.goal_z or 1000)
                    local wx,wz=pos.x-(path.waypoint and path.waypoint.x or 1000),
                        pos.z-(path.waypoint and path.waypoint.z or 1000)
                    if not path.waypoint or dx*dx+dz*dz>.5 or wx*wx+wz*wz<.025
                        or not visible(pos,path.waypoint,Field.radius) then
                        path.waypoint=route(pos,goal)
                        path.goal_x,path.goal_z=goal.x,goal.z
                    end
                    waypoint=path.waypoint
                else
                    waypoint=route(pos,goal)
                end
                local dx, dz = waypoint.x-pos.x, waypoint.z-pos.z
                local d = math.sqrt(dx*dx+dz*dz)
                if d > ((chase and waypoint == goal) and .90 or .10) then
                    pos.yaw = math.atan(dx,-dz)
                    local speed = chase and (emp_active and 3.65 or 3.2) or (emp_active and .85 or 1.55)
                    local step = math.min(speed*clamp(dt,0,.25),d)
                    translate(pos,dx*step/d,dz*step/d)
                end
            end
        end
    end

    return Field
end

local default = build(watch_room, watch_patrol)
local yard = build(signal_yard, signal_patrol)
local loaded={}
-- Maps with a layout file (maps.lua `layout`) build their field from it;
-- pass layout to rebuild one from a table (tests).
function default.for_map(id,layout)
    local map=id and Modules.require("assets/scripts/maps.lua")[id]
    if map and map.layout then
        if not loaded[id] or layout then
            layout = layout or Json.decode(Assets.read_text(map.layout))
            layout.radius,layout.speed=.28,3.8
            loaded[id]=build(layout,layout.patrol)
        end
        return loaded[id]
    end
    if id == "signal_yard" then return yard end
    if id == "watch_room" or id == nil then return default end
    return nil
end
return default
