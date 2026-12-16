-- Transport-agnostic session protocol for trusted private LAN play.
-- Wire packets are object-shaped tables suitable for Vetrace Net.send.
local Lan = { VERSION = 11, HEARTBEAT = 1, TIMEOUT = 6 }
local actions = { move=true, activate=true, strike=true, revive=true, vote=true, card=true, hex=true,
    ready=true, world_use=true, world_lock=true, world_clean=true, banana=true, convict=true, acquit=true, chat=true, mafia_chat=true, faction_chat=true, loadout=true, aim=true, meeting=true, judge=true, realm_chat=true, revenge=true, vision=true, scan_footprint=true, scan_body=true, scan_print=true, hazard=true, guess=true, report_body=true, skip_vote=true }

local function finite(n)
    return type(n) == "number" and n == n and math.abs(n) < math.huge
end

local function integer(n, low, high)
    return finite(n) and n == math.floor(n) and n >= low and n <= high
end

local channel_keys={here=true,mafia=true,veil=true,realm=true}
local function valid_channel(key)
    return type(key)=="string" and channel_keys[key]==true
end

local function packet(kind)
    return { kind = kind, v = Lan.VERSION }
end

local function valid(p)
    return type(p) == "table" and p.v == Lan.VERSION
end

-- Copy only defined public and per-viewer fields. Never forward game tables.
function Lan.project(state, seat)
    local out = {
        phase = state.phase, day = state.day, summary = state.summary,
        winner = state.winner, remaining = state.remaining, motion_time=state.motion_time,
        emp_remaining = state.emp_remaining, players = {}, chat = {},
        audited=state.audited,living=state.living,skip_allowed=state.skip_allowed,
    }
    local me = state.players[seat]
    out.role = me and me.role
    local lens=state.perceptions and state.perceptions[seat]
    out.terror=lens and lens.tier or nil
    if lens and lens.aliases and state.phase=="trial" then out.summary="The accused is on trial. Hear their defense, then decide." end
    out.chat_channels = state.chat_channels and state.chat_channels[seat]
    out.hiding=state.world_private and state.world_private[seat]
    out.world_notice=state.world_notices and state.world_notices[seat]
    out.slipped=state.slips and state.slips[seat]
    out.trial_mode, out.trial_target, out.trial_result=state.trial_mode,state.trial_target,state.trial_result
    local trial=state.trial_views and state.trial_views[seat]
    out.trial_eligible, out.trial_vote=trial and trial.eligible,trial and trial.vote
    local mafia=state.mafia_views and state.mafia_views[seat]
    out.mafia_chat=mafia and mafia.chat
    out.mafia_members=mafia and mafia.members
    -- Movement acknowledgements identify only the recipient's own input.
    out.move_ack,out.move_elapsed,out.move_speed=me and me.move_ack,me and me.move_elapsed,me and me.move_speed
    out.report_feedback=state.report_feedback and state.report_feedback[seat]
    if state.body_reports then
        local public=state.body_reports
        out.body_reports={reports={},missing=public.missing,summary=public.summary}
        for _,r in ipairs(public.reports) do
            out.body_reports.reports[#out.body_reports.reports+1]={
                id=r.id,victim=r.victim,reporter=r.reporter,cause=r.cause,location=r.location}
        end
    end
    out.my_vote=state.votes_view and state.votes_view[seat]
    out.my_skip=state.skips_view and state.skips_view[seat]
    out.emp_active=(state.emp_remaining or 0)>0
    out.show_night_clock=not state.audited or (state.night_clocks and state.night_clocks[seat]==true)
    if not out.show_night_clock and state.phase=="night" then
        out.remaining,out.emp_remaining=nil,nil
    end
    out.clue = state.private_clues and state.private_clues[seat]
    out.perk = state.perks and state.perks[seat]
    out.aim = state.aims and state.aims[seat]
    out.gunshot = state.gunshot
    out.modifiers = state.modifiers
    out.benched = state.benched and state.benched[seat] or nil
    out.silenced = state.silenced==seat
    if state.phase=="night" and me and me.role=="Witch" then
        out.witch_hex=state.witch_hexes and state.witch_hexes[seat]
    end
    out.ballots = state.private_meeting and state.private_meeting[seat]
    out.judgement = out.ballots and state.judgement or nil
    out.realm = state.realm_views and state.realm_views[seat]
    out.revenge = state.revenge and state.revenge[seat] or false
    out.vision = state.vision_views and state.vision_views[seat]
    out.special = state.special_views and state.special_views[seat]
    out.faction_members = out.special and out.special.members
    out.faction_chat = out.special and out.special.chat
    out.corruption = state.corruption
    if me and (me.role=="Doctor" or me.downed) then out.revive_remaining=state.revive_remaining end
    local living_mafia = me and me.alive and me.role == "Mafia"
    local sees_through_emp = living_mafia or (me and me.alive and me.role=="Witch")
    local hide_positions = state.phase == "night" and (state.emp_remaining or 0) > 0
        and not sees_through_emp
    if not hide_positions and not out.hiding and not (out.realm and out.realm.isolated) and not out.revenge then
        out.world=state.world
    end
    if not hide_positions and not out.hiding and not (out.vision and out.vision.on)
        and not (out.realm and out.realm.isolated) and not out.revenge then
        out.field=state.special_field
        out.peels=state.peels
        if state.bodies then
            out.bodies={}
            for _,b in ipairs(state.bodies) do
                out.bodies[#out.bodies+1]={id=b.id,x=b.x,z=b.z,reported=b.reported}
            end
        end
    end
    if living_mafia then
        out.emp_used = state.emp_used == true
        out.strike_used = state.strike_used == true
        if out.strike_used then out.strike_blocked = state.strike_blocked == true end
    end
    if state.phase=="dawn" or state.phase=="discussion" or state.phase=="vote" or state.phase=="trial" then
        for _, entry in ipairs((state.here_views and state.here_views[seat]) or state.chat or {}) do
            out.chat[#out.chat+1] = {name = entry.name, text = entry.text}
        end
    end
    for id, player in ipairs(state.players) do
        local other_detained=state.isolated and state.isolated[id]
        if (out.revenge or (out.vision and out.vision.on)) and state.phase=="night" then hide_positions=true end
        local other_hidden=state.world_private and state.world_private[id]
        local show=id==seat or (not hide_positions and not other_detained and not other_hidden and not out.hiding
            and not (out.realm and out.realm.isolated))
        out.players[id] = {
            name = lens and lens.aliases and lens.aliases[id] or player.name, alive = player.alive,
            role = state.phase == "ended" and player.role or nil,
            connected = player.connected,
            downed = show and player.downed or nil,
            x = show and player.x or nil, z = show and player.z or nil,
            yaw = show and player.yaw or nil,
            lamp = show and not out.emp_active and player.lamp or nil,
            pitch = show and not out.emp_active and player.lamp and player.pitch or nil,
        }
    end
    return out
end

-- Normalize all client-controlled intents. Actor ID is never a wire field.
local function normalized(p, seats)
    if not actions[p.action] then return nil end
    local data = { action = p.action }
    if p.action == "move" then
        if not finite(p.forward) or not finite(p.strafe) or not finite(p.yaw)
            or math.abs(p.forward) > 1 or math.abs(p.strafe) > 1
            or math.abs(p.yaw) > 8 * math.pi then return nil end
        if p.move_id~=nil and not integer(p.move_id,1,2147483646) then return nil end
        if p.lamp~=nil or p.pitch~=nil then
            if type(p.lamp)~="boolean" or not finite(p.pitch) or math.abs(p.pitch)>1.12 then return nil end
            data.lamp,data.pitch=p.lamp,p.pitch
        end
        data.forward, data.strafe, data.yaw, data.move_id = p.forward, p.strafe, p.yaw, p.move_id
    elseif p.action=="strike" or p.action=="revive" or p.action=="vote" or p.action=="card"
        or p.action=="meeting" or p.action=="judge" or p.action=="revenge" or p.action=="report_body" or p.action=="scan_body" or p.action=="scan_print" or p.action=="hex" then
        if not integer(p.target, p.action=="judge" and 0 or 1, (p.action=="report_body" or p.action=="scan_body" or p.action=="scan_print") and 2147483646 or seats) then return nil end
        data.target = p.target
    elseif p.action=="world_use" or p.action=="world_lock" or p.action=="world_clean" then
        if not (p.action=="world_use" and p.target==nil) and not integer(p.target,1,4) then return nil end
        data.target=p.target
    elseif p.action=="guess" then
        if not integer(p.target,1,seats) or type(p.role)~="string" or #p.role>16
            or p.role:find("[^A-Za-z]") then return nil end
        data.target,data.role=p.target,p.role
    elseif p.action=="aim" then
        if p.target~=nil and not integer(p.target,1,seats) then return nil end
        data.target=p.target
    elseif p.action=="loadout" then
        if type(p.loadout)~="table" then return nil end
        local loadout={}
        for _,faction in ipairs({"Town","Mafia","Veil"}) do
            local id=p.loadout[faction]
            if id~=nil then
                if type(id)~="string" or #id>16 or id:find("[^a-z_]") then return nil end
                loadout[faction]=id
            end
        end
        data.loadout=loadout
    elseif p.action=="chat" or p.action=="realm_chat" or p.action=="faction_chat" or p.action=="mafia_chat" then
        if type(p.text) ~= "string" or #p.text < 1 or #p.text > 80
            or p.text:find("[^ -~]") then return nil end
        data.text = p.text
    end
    return data
end

function Lan.host(opts)
    local host = {}
    local sessions, seats = {}, {}
    local max_seats = opts.max_seats or 6
    local revision, generation = 0, 0

    function host.poll()
        local expired = {}
        for addr, session in pairs(sessions) do
            if opts.now() - session.last_seen >= Lan.TIMEOUT then expired[#expired + 1] = addr end
        end
        for _, addr in ipairs(expired) do
            local seat = sessions[addr].seat
            sessions[addr], seats[seat] = nil, nil
            if opts.on_leave then opts.on_leave(seat) end
        end
    end

    function host.receive(addr, p)
        if type(addr) ~= "string" or not valid(p) then return false end
        host.poll()
        local session = sessions[addr]
        if p.kind == "join" then
            if not integer(p.attempt, 1, 2147483647) then return false end
            local required_map = opts.map_id or "watch_room"
            if p.map_id ~= required_map then
                local reply = packet("reject")
                reply.attempt, reply.reason, reply.map_id = p.attempt, "wrong_map", required_map
                opts.send(addr, reply)
                return false
            end
            if not session then
                if opts.can_join and not opts.can_join() then return false end
                local available
                for i = 2, max_seats do if not seats[i] then available = i; break end end
                if not available then return false end
                generation = generation + 1
                session = { seat = available, generation = generation, seq = 0,
                    attempt = p.attempt, last_seen = opts.now() }
                sessions[addr], seats[available] = session, addr
                if opts.on_join then opts.on_join(available) end
            end
            if session.attempt ~= p.attempt then return false end
            session.last_seen = opts.now()
            local reply = packet("welcome")
            reply.attempt, reply.seat, reply.generation = p.attempt, session.seat, session.generation
            opts.send(addr, reply)
            return true
        end
        if not session or p.generation ~= session.generation
            or not integer(p.seq, session.seq + 1, 2147483647) then return false end
        local intent
        if p.kind == "intent" then
            intent = normalized(p, max_seats)
            if not intent then return false end
        elseif p.kind=="chat_query" then
            if not valid_channel(p.channel) or not integer(p.offset,0,48) or not opts.on_chat_page then return false end
        elseif p.kind ~= "ping" then
            return false
        end
        session.seq, session.last_seen = p.seq, opts.now()
        if p.kind=="chat_query" then
            if session.last_chat_query and session.last_seen-session.last_chat_query<.075 then return true end
            session.last_chat_query=session.last_seen
            local page=opts.on_chat_page(session.seat,p.channel,p.offset)
            local reply=packet("chat_page")
            reply.generation,reply.seq,reply.channel,reply.requested=session.generation,p.seq,p.channel,p.offset
            reply.page=page
            opts.send(addr,reply)
        end
        if intent and opts.on_intent then opts.on_intent(session.seat, intent) end
        return true
    end

    function host.publish(state)
        host.poll()
        revision = revision + 1
        for addr, session in pairs(sessions) do
            local p = packet("snapshot")
            p.generation, p.revision = session.generation, revision
            p.view = Lan.project(state, session.seat)
            opts.send(addr, p)
        end
    end

    function host.seat_of(addr)
        return sessions[addr] and sessions[addr].seat
    end

    return host
end

function Lan.join(opts)
    local client = { seat = nil, view = nil, problem = nil }
    local attempt = opts.attempt or math.random(1, 2147483647)
    local seq, revision = 0, 0
    local generation, last_sent, last_seen
    local pending_chat, completed_chat

    local function send(p)
        last_sent = opts.now()
        opts.send(opts.host, p)
    end

    function client.poll()
        local now = opts.now()
        if client.seat and now - last_seen >= Lan.TIMEOUT then
            client.seat, client.view, generation = nil, nil, nil
            attempt = attempt % 2147483647 + 1
            seq, revision, last_sent = 0, 0, nil
            pending_chat,completed_chat=nil,nil
        end
        if last_sent and now - last_sent < Lan.HEARTBEAT then return end
        if client.seat then
            local p = packet("ping")
            seq = seq + 1
            p.seq, p.generation = seq, generation
            send(p)
        else
            local p = packet("join")
            p.attempt, p.map_id = attempt, opts.map_id or "watch_room"
            send(p)
        end
    end

    function client.receive(addr, p)
        if addr ~= opts.host or not valid(p) then return false end
        if p.kind == "reject" and not client.seat and p.attempt == attempt and p.reason == "wrong_map" then
            if type(p.map_id)=="string" and #p.map_id<=32 and p.map_id:match("^[a-z][a-z0-9_]*$") then
                client.problem=p.map_id
            end
            return true
        end
        if p.kind == "welcome" and not client.seat and p.attempt == attempt
            and integer(p.seat, 2, opts.max_seats or 6) and integer(p.generation, 1, 2147483647) then
            client.seat, generation, last_seen, client.problem = p.seat, p.generation, opts.now(), nil
            return true
        end
        if p.kind=="chat_page" and client.seat and p.generation==generation
            and pending_chat and p.seq==pending_chat.seq and p.channel==pending_chat.channel
            and p.requested==pending_chat.offset then
            local requested_epoch=pending_chat.epoch
            pending_chat=nil
            local channels=client.view and client.view.chat_channels
            if channels and channels[p.channel] and type(p.page)=="table"
                and p.page.epoch==requested_epoch and channels[p.channel].epoch==requested_epoch and integer(p.page.offset,0,48) and integer(p.page.total,0,48)
                and type(p.page.rows)=="table" and #p.page.rows<=6 then
                completed_chat={channel=p.channel,requested=p.requested,rows=p.page.rows,offset=p.page.offset,total=p.page.total,epoch=requested_epoch}
            else completed_chat=nil end
            return true
        end
        if p.kind ~= "snapshot" or not client.seat or p.generation ~= generation
            or not integer(p.revision, revision + 1, 2147483647)
            or type(p.view) ~= "table" then return false end
        revision, last_seen, client.view = p.revision, opts.now(), p.view
        local channels=p.view.chat_channels or {}
        local function current(request)
            local entry=channels[request.channel]
            return entry and entry.epoch==request.epoch
        end
        if completed_chat and not current(completed_chat) then completed_chat=nil end
        if pending_chat and not current(pending_chat) then pending_chat=nil end
        return true
    end

    function client.request_chat(channel,offset)
        if not client.seat or not valid_channel(channel) or not integer(offset,0,48) then return false end
        seq=seq+1
        local p=packet("chat_query")
        p.seq,p.generation,p.channel,p.offset=seq,generation,channel,offset
        local channels=client.view and client.view.chat_channels
        pending_chat={seq=seq,channel=channel,offset=offset,epoch=channels and channels[channel] and channels[channel].epoch}
        send(p)
        return true
    end

    function client.chat_page()
        if not completed_chat then return nil end
        local channels=client.view and client.view.chat_channels
        return channels and channels[completed_chat.channel] and completed_chat or nil
    end

    function client.intent(input)
        if not client.seat or type(input) ~= "table" then return false end
        local p = normalized(input, opts.max_seats or 6)
        if not p then return false end
        seq = seq + 1
        p.kind, p.v, p.seq, p.generation = "intent", Lan.VERSION, seq, generation
        send(p)
        return true
    end

    return client
end

return Lan
