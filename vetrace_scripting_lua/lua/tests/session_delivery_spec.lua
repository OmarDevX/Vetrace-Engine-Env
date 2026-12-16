-- Host -> client messages, reliable delivery, events, input acks, leaving
-- and resets: the parts of the session that mirror the Rust game driver.
local Session = Modules.require("vetrace/net/session.lua")
local now = 0
local function clock() return now end
local wire, endpoints = {}, {}
local function sender(from)
    return function(to, packet) wire[#wire + 1] = { from = from, to = to, packet = packet } end
end
local function flush(drop)
    local guard = 0
    while #wire > 0 do
        guard = guard + 1
        assert(guard < 1000)
        local item = table.remove(wire, 1)
        if not (drop and drop(item)) and endpoints[item.to] then endpoints[item.to].receive(item.from, item.packet) end
    end
end

local from_clients, left = {}, {}
local host = Session.host({
    now = clock, send = sender("host"), protocol = "demo", version = 1, max_seats = 3,
    validate_message = function(data) return data end,
    on_message = function(seat, data) from_clients[#from_clients + 1] = seat .. ":" .. data.n end,
    on_leave = function(seat) left[#left + 1] = seat end,
})
endpoints.host = host

local function client(name)
    local got = { messages = {}, events = {} }
    local c = Session.join({
        now = clock, send = sender(name), protocol = "demo", version = 1, host = "host", max_seats = 3,
        on_message = function(data) got.messages[#got.messages + 1] = data.n end,
        on_event = function(data) got.events[#got.events + 1] = data.n end,
    })
    endpoints[name] = c
    c.poll()
    flush()
    return c, got
end
local a, got_a = client("a")
local b, got_b = client("b")
assert(a.seat == 2 and b.seat == 3)

-- Host -> client messages, to one seat or all of them.
assert(host.send(2, { n = 1 }) and not host.send(9, { n = 1 }) and host.broadcast({ n = 2 }) == 2)
flush()
assert(table.concat(got_a.messages, ",") == "1,2" and table.concat(got_b.messages, ",") == "2")
-- Replays of a host message are dropped.
assert(not a.receive("host", { p = "demo", v = 1, kind = "message", generation = 1, seq = 1, data = { n = 99 } }))

-- Unreliable messages are simply lost; reliable ones are resent until acked.
host.send(2, { n = 3 })
host.send(2, { n = 4 }, { reliable = true })
flush(function() return true end)
assert(#got_a.messages == 2 and host.unacked(2) == 1)
now = now + .1
host.poll()
flush()
assert(#got_a.messages == 2, "not due yet")
now = now + .1
host.poll()
-- The resend arrives, but the ack is lost: the host sends it again, and the
-- client acknowledges the copy without delivering it twice.
flush(function(item) return item.from == "a" end)
assert(table.concat(got_a.messages, ",") == "1,2,4" and host.unacked(2) == 1)
now = now + .2
host.poll()
flush()
assert(table.concat(got_a.messages, ",") == "1,2,4" and host.unacked(2) == 0)

-- Client -> host reliable messages work the same way.
assert(a.send({ n = 5 }, { reliable = true }))
flush(function(item) return item.to == "host" end)
assert(#from_clients == 0 and a.unacked() == 1)
now = now + .2
a.poll()
flush(function(item) return item.to == "a" end) -- the host's ack is lost
assert(table.concat(from_clients, ",") == "2:5" and a.unacked() == 1)
now = now + .2
a.poll()
flush()
assert(table.concat(from_clients, ",") == "2:5" and a.unacked() == 0, "delivered once")

-- Events ride on the next publish; each state acks the client's input.
local seq = a.send({ n = 6 })
flush()
assert(host.event({ n = 10 }) and host.event({ n = 11 }) and not host.event("x") and host.pending_events() == 2)
host.publish({})
flush()
assert(table.concat(got_a.events, ",") == "10,11" and table.concat(got_b.events, ",") == "10,11")
assert(host.pending_events() == 0 and a.acked == seq, tostring(a.acked) .. " vs " .. tostring(seq))
host.publish({})
flush()
assert(#got_a.events == 2, "events are sent once")

-- A kicked client is told to rejoin straight away (no timeout wait).
host.kick(3)
assert(b.seat == 3)
now = now + 1.1
b.poll()
flush()
assert(b.seat == 3 and host.seat_of("b") == 3, "reset and rejoined")
-- A reset for an older connection is ignored.
assert(b.receive("host", { p = "demo", v = 1, kind = "reset", generation = 1 }) == false and b.seat == 3)

-- Leaving frees the seat at once and stops the client.
assert(a.leave() and not a.leave())
flush()
assert(a.left and a.seat == nil and host.seat_of("a") == nil and left[#left] == 2)
now = now + 5
a.poll()
assert(#wire == 0, "a client that left stays quiet")
print("session delivery ok")
