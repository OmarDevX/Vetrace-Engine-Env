-- Authority-side ground traces. Viewers only receive nearby anonymous prints.
local Trails = { TTL = 6, STEP = .50, CAP = 32, SCANS=3, SCAN_RANGE=4, WINDUP=1.25 }

function Trails.new()
    return { tracks = {}, prints = {}, scans = {}, pending = {} }
end

function Trails.tick(state, dt, positions, players)
    if type(dt) ~= "number" or dt ~= dt or dt <= 0 then return end
    for i = #state.prints, 1, -1 do
        local print = state.prints[i]
        print.age = print.age + dt
        if print.age >= Trails.TTL then table.remove(state.prints, i) end
    end

    for id, p in ipairs(positions) do
        if players[id] and players[id].alive then
            local track = state.tracks[id]
            if not track then
                state.tracks[id] = { x = p.x, z = p.z, side = -1 }
            else
                local dx, dz = p.x - track.x, p.z - track.z
                local distance = math.sqrt(dx * dx + dz * dz)
                if distance > 4 then
                    -- A reset/teleport isn't movement and mustn't draw a line.
                    track.x, track.z = p.x, p.z
                elseif distance >= Trails.STEP then
                    local ux, uz = dx / distance, dz / distance
                    local yaw = math.atan(dx, -dz)
                    for _ = 1, math.floor(distance / Trails.STEP) do
                        track.x, track.z = track.x + ux * Trails.STEP, track.z + uz * Trails.STEP
                        local offset = track.side * .115
                        state.prints[#state.prints + 1] = {
                            x = track.x - uz * offset,
                            z = track.z + ux * offset,
                            yaw = yaw, owner = id, age = 0,
                        }
                        track.side = -track.side
                        if #state.prints > Trails.CAP then table.remove(state.prints, 1) end
                    end
                end
            end
        else
            state.tracks[id] = nil
        end
    end
end

function Trails.view(state, viewer, positions, maxrange)
    local out, p = {}, positions[viewer]
    if not p or type(maxrange) ~= "number" or maxrange < 0 then return out end
    local range_sq = maxrange * maxrange
    for _, print in ipairs(state.prints) do
        local dx, dz = p.x - print.x, p.z - print.z
        if print.owner ~= viewer and dx * dx + dz * dz <= range_sq then
            out[#out + 1] = { x = print.x, z = print.z, yaw = print.yaw, age = print.age }
        end
    end
    return out
end

-- Request contains no owner ID. Resolve a visible print on the host from the
-- Detective's camera direction, and send names only in their private result.
local function aimed(state,viewer,positions,field,locked)
    local own=positions[viewer]
    if not own then return nil end
    local recent=state.scans[viewer] or {count=0}
    if recent.count>=Trails.SCANS then return nil end
    local points,visibles,prints={own},{{alive=true}},{}
    for _,print in ipairs(state.prints) do
        if (not locked or locked==print) and print.owner~=viewer
            and (not print.scanned_by or not print.scanned_by[viewer]) then
            points[#points+1],visibles[#points+1]=print,{alive=true}
            prints[#points]=print
        end
    end
    local index=field.aim(points,visibles,1,Trails.SCAN_RANGE)
    return prints[index]
end

function Trails.scan(state,viewer,positions,players,field,locked)
    local print=aimed(state,viewer,positions,field,locked)
    if not print or not players[print.owner] then return nil end
    local own=positions[viewer]
    local recent=state.scans[viewer] or {count=0}
    local owner, to=players[print.owner],positions[print.owner]
    local yaw=to and owner.alive and math.atan(to.x-own.x,own.z-to.z) or print.yaw
    local dirs={"N","NE","E","SE","S","SW","W","NW"}
    local direction=dirs[1+math.floor((yaw+math.pi/8)/(math.pi/4))%8]
    print.scanned_by=print.scanned_by or {}
    print.scanned_by[viewer]=true
    recent.count=recent.count+1
    recent.result={name=owner.name,age=math.floor(print.age+.5),direction=direction}
    state.scans[viewer]=recent
    return recent.result
end

function Trails.begin_scan(state,viewer,positions,field)
    if state.pending[viewer] then return false end
    local print=aimed(state,viewer,positions,field)
    if not print then return false end
    state.pending[viewer]={print=print,remaining=Trails.WINDUP}
    return true
end

-- Wind-up is canceled as soon as the original trace is lost. Looking at a
-- different trace never transfers an in-progress scan or spends a charge.
function Trails.tick_scan(state,viewer,dt,active,positions,players,field)
    local pending=state.pending[viewer]
    if not pending then return end
    if not active or not aimed(state,viewer,positions,field,pending.print) then
        state.pending[viewer]=nil
        return
    end
    pending.remaining=pending.remaining-dt
    if pending.remaining<=1e-7 then
        state.pending[viewer]=nil
        return Trails.scan(state,viewer,positions,players,field,pending.print)
    end
end

function Trails.scan_view(state,viewer)
    local recent=state.scans[viewer]
    return recent and recent.result or nil, Trails.SCANS-(recent and recent.count or 0),
        state.pending[viewer] and state.pending[viewer].remaining or nil
end

return Trails
