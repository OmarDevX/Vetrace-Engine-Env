-- Last Lantern's LAN rules on top of the engine's lobby session
-- (vetrace/net/session.lua) and UDP link (vetrace/net/link.lua). The engine
-- owns joining, seats, liveness, ordering and delivery; this file owns which
-- intents exist, what each seat may see, and the chat-history requests.
local Session = Modules.require("vetrace/net/session.lua")
local Link = Modules.require("vetrace/net/link.lua")
local Check = Modules.require("vetrace/check.lua")
local Lan = { VERSION = 12, PROTOCOL = "last-lantern", CHANNEL = "last-lantern",
    DEFAULT_ADDRESS = "127.0.0.1:28842", POLL_LIMIT = 64 }
local actions = { move=true, activate=true, strike=true, revive=true, vote=true, card=true, hex=true,
    ready=true, world_use=true, world_lock=true, world_clean=true, banana=true, convict=true, acquit=true, chat=true, mafia_chat=true, faction_chat=true, loadout=true, aim=true, meeting=true, judge=true, realm_chat=true, revenge=true, vision=true, scan_footprint=true, scan_body=true, scan_print=true, hazard=true, guess=true, report_body=true, skip_vote=true }

local finite, integer = Check.finite, Check.integer

local channel_keys={here=true,mafia=true,veil=true,realm=true}
local function valid_channel(key)
    return type(key)=="string" and channel_keys[key]==true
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

-- Chat history pages are requested by clients and answered by the host.
-- A page is only shown while its channel's epoch (cleared on phase change)
-- still matches the one it was requested for.
local function chat_tracker()
    local tracker = { pending = nil, completed = nil }
    local function current(view, request)
        local entry = view and view.chat_channels and view.chat_channels[request.channel]
        return entry ~= nil and entry.epoch == request.epoch
    end
    function tracker.sent(data, view)
        local channels = view and view.chat_channels
        tracker.pending = { data = data, channel = data.channel, offset = data.offset,
            epoch = channels and channels[data.channel] and channels[data.channel].epoch }
    end
    function tracker.reply(request, reply, view)
        local pending = tracker.pending
        if not pending or pending.data ~= request or type(reply) ~= "table"
            or reply.channel ~= pending.channel or reply.requested ~= pending.offset then return end
        tracker.pending = nil
        local page = reply.page
        if current(view, pending) and type(page) == "table" and page.epoch == pending.epoch
            and integer(page.offset, 0, 48) and integer(page.total, 0, 48)
            and type(page.rows) == "table" and #page.rows <= 6 then
            tracker.completed = { channel = pending.channel, requested = pending.offset, rows = page.rows,
                offset = page.offset, total = page.total, epoch = pending.epoch }
        else tracker.completed = nil end
    end
    -- Returns true when an unanswered request went stale.
    function tracker.view(view)
        if tracker.completed and not current(view, tracker.completed) then tracker.completed = nil end
        if tracker.pending and not current(view, tracker.pending) then
            tracker.pending = nil
            return true
        end
    end
    function tracker.page(view)
        local done = tracker.completed
        local channels = view and view.chat_channels
        return done and channels and channels[done.channel] and done or nil
    end
    return tracker
end

-- Engine session options for this game. opts: now, max_seats, map_id,
-- on_join(seat), on_leave(seat), on_intent(seat, intent),
-- on_chat_page(seat, channel, offset), can_join(), and for joiners
-- host/attempt/send as the engine session takes them.
function Lan.options(opts, tracker)
    local max_seats = opts.max_seats or 6
    local out = {}
    for key, value in pairs(opts) do out[key] = value end
    out.protocol, out.version, out.max_seats = Lan.PROTOCOL, Lan.VERSION, max_seats
    out.compat = { map = opts.map_id or "watch_room" }
    out.project = Lan.project
    out.validate_message = function(data) return normalized(data, max_seats) end
    out.on_message = opts.on_intent
    out.can_join = opts.can_join and function() return opts.can_join() end
    if opts.on_chat_page then
        out.validate_request = function(data)
            if valid_channel(data.channel) and integer(data.offset, 0, 48) then
                return { channel = data.channel, offset = data.offset }
            end
        end
        out.on_request = function(seat, data)
            return { channel = data.channel, requested = data.offset,
                page = opts.on_chat_page(seat, data.channel, data.offset) }
        end
    end
    if tracker then
        local session
        out.on_view = function(view)
            if tracker.view(view) and session then session.forget_requests() end
        end
        out.on_reply = function(request, reply) tracker.reply(request, reply, out.current_view()) end
        out.on_seat = function(seat) if not seat then tracker.pending, tracker.completed = nil, nil end end
        out.bind = function(s) session = s end
        out.current_view = function() return session and session.view end
    end
    return out
end

-- The game's client API over an engine session (or link) client.
local function client_api(max_seats, tracker, view_of, request, send, problem_of)
    local api = {}
    function api.intent(input)
        if type(input) ~= "table" then return false end
        local data = normalized(input, max_seats)
        if not data then return false end
        return send(data)
    end
    function api.request_chat(channel, offset)
        if not valid_channel(channel) or not integer(offset, 0, 48) then return false end
        local data = { channel = channel, offset = offset }
        if not request(data) then return false end
        tracker.sent(data, view_of())
        return true
    end
    function api.chat_page()
        return tracker.page(view_of())
    end
    -- The host's map id when it refused us for running another map.
    function api.map_problem()
        local problem = problem_of()
        if problem and problem.reason == "mismatch" and problem.key == "map" and Check.id(problem.expected) then
            return problem.expected
        end
    end
    return api
end

-- Session-level host and client (transport supplied by the caller).
function Lan.host(opts)
    return Session.host(Lan.options(opts))
end

function Lan.join(opts)
    local tracker = chat_tracker()
    local cfg = Lan.options(opts, tracker)
    local session = Session.join(cfg)
    cfg.bind(session)
    local api = client_api(cfg.max_seats, tracker, function() return session.view end, session.request, session.send,
        function() return session.problem end)
    api.poll, api.receive, api.session = session.poll, session.receive, session
    return setmetatable(api, { __index = function(_, key)
        if key == "seat" or key == "view" then return session[key] end
        if key == "problem" then return api.map_problem() end
    end })
end

-- Open a real UDP link. Same opts as Lan.options plus mode and address.
-- Returns the game's link API (update, publish, intent, view, ...) or nil, err.
function Lan.open(opts)
    local tracker = opts.mode == "join" and chat_tracker() or nil
    local cfg = Lan.options(opts, tracker)
    cfg.channel, cfg.default_address = Lan.CHANNEL, Lan.DEFAULT_ADDRESS
    cfg.poll_limit = (opts.max_seats or 6) > 6 and Lan.POLL_LIMIT * 2 or Lan.POLL_LIMIT
    local link, err = Link.open(cfg)
    if not link then return nil, err end
    if cfg.bind then cfg.bind(link.session) end
    local api = tracker and client_api(cfg.max_seats, tracker, link.view, link.request, link.send, link.problem) or {}
    api.address, api.local_address = link.address, link.local_address
    api.update, api.publish, api.close = link.update, link.publish, link.close
    api.view = function() return link.view(), link.seat() end
    if not tracker then
        api.intent = function() return false end
        api.request_chat = function() return false end
        api.chat_page = function() return nil end
        api.map_problem = function() return nil end
    end
    return api
end

return Lan
