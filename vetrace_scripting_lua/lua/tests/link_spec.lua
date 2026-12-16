local Link = Modules.require("vetrace/net/link.lua")
local now, registry = 0, {}
local function clock() return now end

-- In-memory stand-in for the engine's Net API (same calls and shapes).
local function fake_net(ephemeral)
    local net, endpoint, inbox, polled = {}, nil, {}, nil
    function net.is_open() return endpoint ~= nil end
    function net.open(_, addr)
        if addr:sub(-2) == ":0" then addr = ephemeral end
        assert(not registry[addr], "address in use")
        endpoint, registry[addr] = addr, inbox
    end
    function net.local_addr() return endpoint end
    function net.send(_, addr, data)
        local queue = assert(registry[addr], "No route")
        queue[#queue + 1] = { addr = endpoint, data = data }
    end
    function net.poll(_, limit)
        polled = limit
        local out = {}
        for i = 1, math.min(limit, #inbox) do out[i] = table.remove(inbox, 1) end
        return out
    end
    function net.close() registry[endpoint], endpoint = nil, nil end
    net.limit = function() return polled end
    return net
end

-- Address parsing.
assert(Link.parse_address(" 127.000.0.1:28842 ") == "127.0.0.1:28842")
assert(select(3, Link.parse_address("127.0.0.1:1")) == true)
assert(Link.parse_address("192.168.1.25:28842") and Link.parse_address("10.0.0.1:1") and Link.parse_address("172.20.0.1:1"))
assert(not Link.parse_address("172.32.0.1:1") and not Link.parse_address("8.8.8.8:53"))
assert(Link.parse_address("8.8.8.8:53", { private_only = false }) == "8.8.8.8:53")
assert(not Link.parse_address("127.0.0.1:0") and Link.parse_address("127.0.0.1:0", { allow_zero_port = true }))
assert(not Link.parse_address("256.0.0.1:1") and not Link.parse_address("127.0.0.1:70000") and not Link.parse_address(nil))
assert(not Link.parse_address("localhost:1"))

local base = { channel = "demo", protocol = "demo", version = 1, now = clock, max_seats = 3,
    default_address = "127.0.0.1:28842", compat = { map = "yard" } }
local function options(extra)
    local out = {}
    for k, v in pairs(base) do out[k] = v end
    for k, v in pairs(extra) do out[k] = v end
    return out
end

assert(not Link.open(options({ mode = "spectate", net = fake_net("x") })))
assert(not Link.open(options({ mode = "host", address = "0.0.0.0:28842", net = fake_net("x") })))
assert(not Link.open(options({ mode = "join", address = "123.1.1.2:28842", net = fake_net("x") })))

local got
local host_net = fake_net("127.0.0.1:30001")
local host = assert(Link.open(options({ mode = "host", net = host_net,
    project = function(state, seat) return { mine = state.secret[seat] } end,
    validate_message = function(data) return type(data.go) == "number" and data or nil end,
    on_message = function(seat, data) got = { seat, data.go } end,
    on_request = function(seat, data) return { echo = data.ask, seat = seat } end,
    validate_request = function(data) return data end })))
assert(host.address == "127.0.0.1:28842" and host.seat() == 1)
assert(not Link.open(options({ mode = "host", net = host_net })), "one link per channel")
local reply, heard, events = nil, {}, {}
local client = assert(Link.open(options({ mode = "join", address = " 127.0.0.1:28842", net = fake_net("127.0.0.1:30002"),
    on_reply = function(request, answer) reply = answer.echo .. "@" .. answer.seat end,
    on_message = function(data) heard[#heard + 1] = data.say end,
    on_event = function(data) events[#events + 1] = data.n end })))
assert(client.address == "127.0.0.1:28842" and client.local_address == "127.0.0.1:30002")
assert(client.update() and host.update() and client.update())
assert(client.seat() == 2 and not client.problem())
assert(host_net.limit() == 64, "default poll limit")
assert(host.publish({ secret = { [2] = "two" } }))
assert(client.update() and client.view().mine == "two")
assert(not client.publish({}) and not host.send({}) and host.view() == nil)
assert(client.send({ go = 7 }) and host.update() and got[1] == 2 and got[2] == 7)
assert(client.request({ ask = "q" }) and host.update() and client.update() and reply == "q@2")
-- Host -> client messages and events.
assert(host.message(2, { say = "one" }) and host.broadcast({ say = "all" }, { reliable = true }))
assert(not host.message(3, { say = "nobody" }) and not client.message(2, {}) and not client.event({}))
assert(host.event({ n = 4 }) and host.publish({ secret = {} }) and client.update())
assert(table.concat(heard, ",") == "one,all" and events[1] == 4)
assert(host.update() and host.session.unacked(2) == 0, "client acked the reliable broadcast")

-- A client on the wrong map hears why.
local wrong = assert(Link.open(options({ mode = "join", channel = "demo2", compat = { map = "mall" },
    net = fake_net("127.0.0.1:30003") })))
assert(wrong.update() and host.update() and wrong.update())
assert(wrong.problem().key == "map" and wrong.problem().expected == "yard" and not wrong.seat())

-- Send failures surface as errors instead of crashing.
local broken = fake_net("127.0.0.1:30004")
local orphan = assert(Link.open(options({ mode = "join", channel = "demo3", address = "127.0.0.1:39999", net = broken })))
local ok, err = orphan.update()
assert(not ok and err:find("No route"))

-- Leaving frees the seat right away.
assert(not host.leave() and client.leave() and host.update() and host.session.seat_of("127.0.0.1:30002") == nil)

assert(host.close() and host.close())
assert(not host.update() and not host.is_open() and host.seat() == nil)
assert(client.close() and not client.send({ go = 1 }))
print("link ok")
