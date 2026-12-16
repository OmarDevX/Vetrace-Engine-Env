-- Vetrace standard library: host-authoritative lobby sessions.
--
--   local Session = Modules.require("vetrace/net/session.lua")
--
-- Transport-agnostic: you give it `send(addr, packet)` and feed it received
-- packets with `receive(addr, packet)`. `vetrace/net/link.lua` wires it to the
-- engine's UDP `Net` API. Packets are plain tables (JSON-safe).
--
-- The session handles everything that is not game rules:
--   * joining: seats, retries, reconnect detection, a "full" reply, and
--     compatibility checks (protocol, version and any `compat` values such
--     as a map id) with a clear rejection reason
--   * liveness: heartbeats (answered by the host) and timeouts on both sides
--   * ordering: per-connection sequence numbers; stale or replayed packets
--     are dropped
--   * state: the host publishes one game state, and each seat receives only
--     what `project(state, seat)` returns for it
--   * messages: client -> host messages, passed through the game's
--     `validate_message` before the host sees them
--   * requests: client -> host questions with a matched reply, rate limited
--
-- Seat 1 is the host's own player; remote players get seats 2..max_seats.
local Check = Modules.require("vetrace/check.lua")

local Session = {
    HEARTBEAT = 1,          -- seconds between keep-alives when idle
    TIMEOUT = 6,            -- seconds of silence before a peer is dropped
    REQUEST_INTERVAL = .075, -- minimum seconds between requests from one peer
    MAX_PENDING = 32,       -- unanswered requests a client remembers
    MAX_INT = 2147483647,
}

local function config(opts, side)
    assert(type(opts) == "table", side .. " options are required")
    assert(type(opts.now) == "function", side .. ": now() is required")
    assert(type(opts.send) == "function", side .. ": send(addr, packet) is required")
    assert(Check.text(opts.protocol, 1, 64), side .. ": protocol must be a short string")
    assert(Check.integer(opts.version, 0, Session.MAX_INT), side .. ": version must be an integer")
    return {
        heartbeat = opts.heartbeat or Session.HEARTBEAT,
        timeout = opts.timeout or Session.TIMEOUT,
        max_seats = opts.max_seats or 2,
    }
end

local function envelope(opts, kind)
    return { p = opts.protocol, v = opts.version, kind = kind }
end

local function ours(opts, p)
    return type(p) == "table" and p.p == opts.protocol and p.v == opts.version and type(p.kind) == "string"
end

-- A compat value must be a short string, an integer or a boolean.
local function compat_value(value)
    return Check.text(value, 0, 64, "[ -~]") or Check.integer(value, -Session.MAX_INT, Session.MAX_INT)
        or type(value) == "boolean"
end

-------------------------------------------------------------------- host --

-- opts:
--   now(), send(addr, packet), protocol, version     required
--   max_seats            highest seat number (default 2)
--   compat               table of values clients must match, e.g. {map="yard"}
--   project(state, seat) -> the view to send that seat (default: state)
--   validate_message(data, seat) -> cleaned data, or nil to drop it
--   on_message(seat, data)
--   validate_request(data, seat) -> cleaned data, or nil
--   on_request(seat, data) -> reply table (or nil for no reply)
--   can_join(addr) -> false to refuse new players (e.g. mid-match)
--   on_join(seat), on_leave(seat)
--   heartbeat, timeout, request_interval      tuning, in seconds
function Session.host(opts)
    local cfg = config(opts, "host")
    local request_interval = opts.request_interval or Session.REQUEST_INTERVAL
    local compat = opts.compat or {}
    for key, value in pairs(compat) do
        assert(Check.text(key, 1, 32) and compat_value(value), "compat values must be short strings, integers or booleans")
    end
    local host = {}
    local peers, seats = {}, {}
    local revision, generation = 0, 0

    local function leave(addr)
        local peer = peers[addr]
        peers[addr], seats[peer.seat] = nil, nil
        if opts.on_leave then opts.on_leave(peer.seat) end
    end

    -- Drop peers that went silent.
    function host.poll()
        local now, expired = opts.now(), {}
        for addr, peer in pairs(peers) do
            if now - peer.last_seen >= cfg.timeout then expired[#expired + 1] = addr end
        end
        table.sort(expired, function(a, b) return peers[a].seat < peers[b].seat end)
        for _, addr in ipairs(expired) do leave(addr) end
    end

    local function reject(addr, attempt, reason, key)
        local reply = envelope(opts, "reject")
        reply.attempt, reply.reason = attempt, reason
        if key ~= nil then reply.key, reply.expected = key, compat[key] end
        opts.send(addr, reply)
        return false
    end

    local function join(addr, p)
        if not Check.integer(p.attempt, 1, Session.MAX_INT) then return false end
        local their = type(p.compat) == "table" and p.compat or {}
        local keys = {}
        for key in pairs(compat) do keys[#keys + 1] = key end
        table.sort(keys)
        for _, key in ipairs(keys) do
            if their[key] ~= compat[key] then return reject(addr, p.attempt, "mismatch", key) end
        end
        local peer = peers[addr]
        if peer and peer.attempt ~= p.attempt then
            -- The same address restarted its client: free the old seat first.
            leave(addr)
            peer = nil
        end
        if not peer then
            if opts.can_join and not opts.can_join(addr) then return reject(addr, p.attempt, "closed") end
            local free
            for seat = 2, cfg.max_seats do
                if not seats[seat] then free = seat; break end
            end
            if not free then return reject(addr, p.attempt, "full") end
            generation = generation + 1
            peer = { seat = free, generation = generation, seq = 0, attempt = p.attempt, last_seen = opts.now() }
            peers[addr], seats[free] = peer, addr
            if opts.on_join then opts.on_join(free) end
        end
        peer.last_seen = opts.now()
        local reply = envelope(opts, "welcome")
        reply.attempt, reply.seat, reply.generation = p.attempt, peer.seat, peer.generation
        opts.send(addr, reply)
        return true
    end

    -- Returns true if the packet was accepted.
    function host.receive(addr, p)
        if type(addr) ~= "string" or not ours(opts, p) then return false end
        host.poll()
        if p.kind == "join" then return join(addr, p) end
        local peer = peers[addr]
        if not peer and (p.kind == "ping" or p.kind == "message" or p.kind == "request") then
            -- A client we don't know thinks it is seated (it was kicked or
            -- timed out, or this host restarted): tell it to join again.
            opts.send(addr, envelope(opts, "reset"))
            return false
        end
        if not peer or p.generation ~= peer.generation
            or not Check.integer(p.seq, peer.seq + 1, Session.MAX_INT) then return false end
        local data
        if p.kind == "message" then
            if type(p.data) ~= "table" then return false end
            data = opts.validate_message and opts.validate_message(p.data, peer.seat)
            if data == nil then return false end
        elseif p.kind == "request" then
            if type(p.data) ~= "table" or not opts.on_request then return false end
            data = opts.validate_request and opts.validate_request(p.data, peer.seat)
            if data == nil then return false end
        elseif p.kind ~= "ping" then
            return false
        end
        peer.seq, peer.last_seen = p.seq, opts.now()
        if p.kind == "ping" then
            -- Answer, so a host that rarely publishes still looks alive.
            local reply = envelope(opts, "pong")
            reply.generation = peer.generation
            opts.send(addr, reply)
        elseif p.kind == "message" then
            if opts.on_message then opts.on_message(peer.seat, data) end
        elseif p.kind == "request" then
            -- Over the limit: accepted (the sequence advances) but not answered.
            if peer.last_request and peer.last_seen - peer.last_request < request_interval then return true end
            peer.last_request = peer.last_seen
            local answer = opts.on_request(peer.seat, data)
            if answer ~= nil then
                local reply = envelope(opts, "reply")
                reply.generation, reply.seq, reply.data = peer.generation, p.seq, answer
                opts.send(addr, reply)
            end
        end
        return true
    end

    -- Send every connected seat its own view of `state`.
    function host.publish(state)
        host.poll()
        revision = revision + 1
        for addr, peer in pairs(peers) do
            local p = envelope(opts, "state")
            p.generation, p.revision = peer.generation, revision
            p.view = opts.project and opts.project(state, peer.seat) or state
            opts.send(addr, p)
        end
    end

    function host.seat_of(addr)
        return peers[addr] and peers[addr].seat
    end

    -- Connected remote seats, ascending.
    function host.seats()
        local out = {}
        for seat = 2, cfg.max_seats do
            if seats[seat] then out[#out + 1] = seat end
        end
        return out
    end

    -- Forget a seat (the client will rejoin if it is still running).
    function host.kick(seat)
        local addr = seats[seat]
        if addr then leave(addr) end
        return addr ~= nil
    end

    return host
end

------------------------------------------------------------------ client --

-- opts:
--   now(), send(addr, packet), protocol, version, host (address)   required
--   max_seats             highest seat the host may assign (default 2)
--   compat                values the host must match (same keys as its compat)
--   attempt               join attempt id (default random)
--   validate_view(view) -> false to ignore a state packet
--   on_view(view), on_reply(request_data, reply_data)
--   on_problem(problem), on_seat(seat or nil)
--   heartbeat, timeout
-- client fields: seat, view, problem ({reason=, key=, expected=} or nil)
function Session.join(opts)
    local cfg = config(opts, "join")
    assert(opts.host ~= nil, "join: host address is required")
    local client = { seat = nil, view = nil, problem = nil }
    local attempt = opts.attempt or math.random(1, Session.MAX_INT)
    local seq, revision = 0, 0
    local generation, last_sent, last_seen
    local pending = {}

    local function send(p)
        last_sent = opts.now()
        opts.send(opts.host, p)
    end

    local function set_seat(seat)
        if client.seat ~= seat then
            client.seat = seat
            if opts.on_seat then opts.on_seat(seat) end
        end
    end

    local function reset()
        set_seat(nil)
        client.view, generation = nil, nil
        attempt = attempt % Session.MAX_INT + 1
        seq, revision, last_sent, pending = 0, 0, nil, {}
    end

    -- Call every frame: joins, keeps the connection alive, notices a lost host.
    function client.poll()
        local now = opts.now()
        if client.seat and now - last_seen >= cfg.timeout then reset() end
        if last_sent and now - last_sent < cfg.heartbeat then return end
        if client.seat then
            local p = envelope(opts, "ping")
            seq = seq + 1
            p.seq, p.generation = seq, generation
            send(p)
        else
            local p = envelope(opts, "join")
            p.attempt, p.compat = attempt, opts.compat
            send(p)
        end
    end

    function client.receive(addr, p)
        if addr ~= opts.host or not ours(opts, p) then return false end
        if p.kind == "reject" then
            if client.seat or p.attempt ~= attempt or not Check.text(p.reason, 1, 16, "[a-z_]") then return false end
            local problem = { reason = p.reason }
            if p.reason == "mismatch" and Check.text(p.key, 1, 32) and compat_value(p.expected) then
                problem.key, problem.expected = p.key, p.expected
            end
            client.problem = problem
            if opts.on_problem then opts.on_problem(problem) end
            return true
        end
        if p.kind == "welcome" then
            if client.seat or p.attempt ~= attempt or not Check.integer(p.seat, 2, cfg.max_seats)
                or not Check.integer(p.generation, 1, Session.MAX_INT) then return false end
            generation, last_seen, client.problem = p.generation, opts.now(), nil
            set_seat(p.seat)
            return true
        end
        if not client.seat or p.generation ~= generation then return false end
        if p.kind == "reset" then
            if client.seat then
                reset()
                client.poll()
            end
            return true
        end
        if p.kind == "pong" then
            last_seen = opts.now()
            return true
        end
        if p.kind == "reply" then
            local request = pending[p.seq]
            if not request then return false end
            pending[p.seq] = nil
            last_seen = opts.now()
            if opts.on_reply then opts.on_reply(request, p.data) end
            return true
        end
        if p.kind ~= "state" or not Check.integer(p.revision, revision + 1, Session.MAX_INT)
            or type(p.view) ~= "table" then return false end
        if opts.validate_view and opts.validate_view(p.view) == false then return false end
        revision, last_seen, client.view = p.revision, opts.now(), p.view
        if opts.on_view then opts.on_view(p.view) end
        return true
    end

    local function outgoing(kind, data)
        if not client.seat or type(data) ~= "table" then return nil end
        seq = seq + 1
        local p = envelope(opts, kind)
        p.seq, p.generation, p.data = seq, generation, data
        send(p)
        return seq
    end

    -- Send a message to the host. Returns false when not seated.
    function client.send(data)
        return outgoing("message", data) ~= nil
    end

    -- Ask the host something; the answer arrives through on_reply. Returns
    -- the request id, or nil when not seated. Unanswered requests are
    -- forgotten on reconnect.
    function client.request(data)
        local id = outgoing("request", data)
        if id then
            pending[id] = data
            -- Rate-limited requests are never answered; keep only recent ones.
            for old in pairs(pending) do
                if old <= id - Session.MAX_PENDING then pending[old] = nil end
            end
        end
        return id
    end

    -- Stop waiting for unanswered requests (e.g. they went stale).
    function client.forget_requests()
        pending = {}
    end

    return client
end

return Session
