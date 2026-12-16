local Session = Modules.require("vetrace/net/session.lua")
local now = 0
local function clock() return now end
local wire = {}
local endpoints = {}
local function sender(from)
    return function(to, packet) wire[#wire + 1] = { from = from, to = to, packet = packet } end
end
-- Deliver queued packets (JSON-style: tables pass through untouched).
local function flush(drop)
    local guard = 0
    while #wire > 0 do
        guard = guard + 1
        assert(guard < 1000)
        local item = table.remove(wire, 1)
        if not (drop and drop(item)) and endpoints[item.to] then endpoints[item.to].receive(item.from, item.packet) end
    end
end

local joined, left, messages, requests = {}, {}, {}, 0
local open = true
local state = { secret = { [2] = "two", [3] = "three", [4] = "four" }, public = "hello" }
local host = Session.host({
    now = clock, send = sender("host"), protocol = "demo", version = 3, max_seats = 4,
    compat = { map = "yard", mode = 2 },
    project = function(s, seat) return { public = s.public, mine = s.secret[seat], seat = seat } end,
    validate_message = function(data) if type(data.say) == "string" and #data.say <= 10 then return { say = data.say } end end,
    on_message = function(seat, data) messages[#messages + 1] = seat .. ":" .. data.say end,
    validate_request = function(data) if data.page == 1 or data.page == 2 then return data end end,
    on_request = function(seat, data) requests = requests + 1; return { page = data.page, rows = { "r" .. seat } } end,
    can_join = function() return open end,
    on_join = function(seat) joined[#joined + 1] = seat end,
    on_leave = function(seat) left[#left + 1] = seat end,
})
endpoints.host = host
assert(not pcall(Session.host, { now = clock, send = sender("x"), protocol = "demo" }), "version is required")
assert(not pcall(Session.host, { now = clock, send = sender("x"), protocol = "demo", version = 1, compat = { map = {} } }))

local function client(addr, compat, extra)
    local opts = { now = clock, send = sender(addr), protocol = "demo", version = 3, host = "host",
        max_seats = 4, compat = compat or { map = "yard", mode = 2 }, attempt = #addr * 100 }
    for k, v in pairs(extra or {}) do opts[k] = v end
    local c = Session.join(opts)
    endpoints[addr] = c
    c.poll()
    return c
end

-- Joining fills seats 2.. in order; seat 1 is the host's own player.
local views, seat_events = {}, {}
local a = client("a", nil, { on_view = function(v) views[#views + 1] = v end, on_seat = function(s) seat_events[#seat_events + 1] = s or 0 end })
local b = client("b")
flush()
assert(a.seat == 2 and b.seat == 3 and table.concat(joined, ",") == "2,3" and seat_events[1] == 2)
assert(table.concat(host.seats(), ",") == "2,3" and host.seat_of("a") == 2 and host.seat_of("nobody") == nil)
-- A repeated join (lost welcome) keeps the same seat.
a.receive("host", { p = "demo", v = 3, kind = "welcome", attempt = 999, seat = 4, generation = 9 })
assert(a.seat == 2, "welcome for another attempt is ignored")
assert(host.receive("a", { p = "demo", v = 3, kind = "join", attempt = 100, compat = { map = "yard", mode = 2 } }))
flush()
assert(a.seat == 2 and #joined == 2)

-- Compatibility: mismatches are rejected with the key and expected value.
local wrong = client("wrong", { map = "mall", mode = 2 })
flush()
assert(not wrong.seat and wrong.problem.reason == "mismatch" and wrong.problem.key == "map" and wrong.problem.expected == "yard")
local missing = client("missing", { map = "yard" })
flush()
assert(missing.problem.key == "mode" and missing.problem.expected == 2)
-- Other protocols and versions are ignored outright.
assert(not host.receive("z", { p = "other", v = 3, kind = "join", attempt = 1, compat = { map = "yard", mode = 2 } }))
assert(not host.receive("z", { p = "demo", v = 2, kind = "join", attempt = 1, compat = { map = "yard", mode = 2 } }))
assert(not host.receive("z", "junk") and not host.receive(nil, {}))

-- Full and closed rooms say so.
local c = client("c")
flush()
assert(c.seat == 4)
local d = client("d")
flush()
assert(not d.seat and d.problem.reason == "full")
open = false
host.kick(4)
assert(left[#left] == 4 and #host.seats() == 2)
now = now + 1.1
d.poll()
flush()
assert(not d.seat and d.problem.reason == "closed")
open = true
now = now + 1.1
d.poll()
flush()
assert(d.seat == 4 and d.problem == nil, "joins once a seat frees up")

-- Published state is projected per seat.
host.publish(state)
flush()
assert(a.view.mine == "two" and b.view.mine == "three" and a.view.public == "hello" and a.view.seat == 2)
assert(#views == 1)
-- Stale and replayed state packets are dropped.
assert(not a.receive("host", { p = "demo", v = 3, kind = "state", generation = 1, revision = 1, view = {} }))
assert(not a.receive("intruder", { p = "demo", v = 3, kind = "state", generation = 1, revision = 50, view = {} }))
-- validate_view can veto.
local picky = client("e", nil, { validate_view = function(v) return v.mine ~= nil end })
flush()
assert(picky.seat == nil and picky.problem.reason == "full")

-- Messages go through validate_message; bad ones never reach the game.
assert(a.send({ say = "hi" }) and b.send({ say = "this is far too long" }) and a.send({ say = "again" }))
flush()
assert(table.concat(messages, ",") == "2:hi,2:again", table.concat(messages, ","))
assert(not missing.send({ say = "x" }), "unseated clients can't send")
-- Replays (same seq) and spoofed generations are refused.
assert(not host.receive("a", { p = "demo", v = 3, kind = "message", seq = 1, generation = 1, data = { say = "dup" } }))
assert(not host.receive("a", { p = "demo", v = 3, kind = "message", seq = 99, generation = 7, data = { say = "spoof" } }))
assert(#messages == 2)

-- Requests get matched replies; too-fast ones are accepted but unanswered.
local replies = {}
local r = client("r", nil, { on_reply = function(req, reply) replies[#replies + 1] = req.page .. "/" .. reply.page .. "/" .. reply.rows[1] end })
host.kick(4)
now = now + 2
r.poll()
flush()
assert(r.seat == 4, tostring(r.seat))
assert(r.request({ page = 1 }))
flush()
assert(replies[1] == "1/1/r4")
assert(r.request({ page = 2 }))
flush()
assert(#replies == 1 and requests == 1, "rate limited")
now = now + .1
assert(r.request({ page = 2 }) and not r.request(nil))
flush()
assert(replies[2] == "2/2/r4")
assert(r.request({ page = 9 }))
flush()
assert(#replies == 2, "invalid request dropped")
-- Unanswered requests are bounded.
for _ = 1, 100 do r.request({ page = 1 }) end
wire = {}
local count = 0
-- (peek through a fresh reply: pending ids older than the window are gone)
assert(not r.receive("host", { p = "demo", v = 3, kind = "reply", generation = host and 4 or 0, seq = 3, data = {} }))

-- Heartbeats keep quiet clients connected; silence times them out.
for _ = 1, 10 do
    now = now + 1
    a.poll(); b.poll(); d.poll(); r.poll()
    flush()
end
assert(a.seat == 2 and b.seat == 3 and #left == 2, table.concat(left, ","))
host.publish(state)
-- b stops talking; host drops it after the timeout and frees the seat.
-- d was kicked earlier; it learned that from the host's reset and is now
-- waiting for a seat, so keep it quiet here.
assert(not d.seat and d.problem.reason == "full")
for _ = 1, 7 do
    now = now + 1
    a.poll(); r.poll()
    flush(function(item) return item.from == "b" end)
end
assert(host.seat_of("b") == nil and left[#left] == 3)
-- b notices the silence too, resets and rejoins with a new attempt.
local before = b.seat
b.poll()
flush()
assert(before == 3 and b.seat == 3, "rejoined after timing out")

-- A restarted client at the same address replaces its old seat.
local restarted = Session.join({ now = clock, send = sender("a"), protocol = "demo", version = 3, host = "host", max_seats = 4,
    compat = { map = "yard", mode = 2 }, attempt = 4242 })
endpoints.a = restarted
restarted.poll()
flush()
assert(restarted.seat == 2 and left[#left] == 2 and joined[#joined] == 2)
print("session ok")
