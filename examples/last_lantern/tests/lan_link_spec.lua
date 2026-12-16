dofile("tests/modules.lua")
-- Last Lantern over the engine link (vetrace/net/link.lua), with an
-- in-memory stand-in for the engine's Net API.
local Lan = dofile("assets/scripts/lan_session.lua")
local now, registry = 0, {}
local function clock() return now end

local function native(ephemeral)
    local api, endpoint = {}, nil
    local inbox = {}
    function api.is_open() return endpoint ~= nil end
    function api.open(_, addr)
        if addr:sub(-2) == ":0" then addr = ephemeral end
        assert(not registry[addr])
        endpoint = addr
        registry[addr] = inbox
    end
    function api.local_addr() return endpoint end
    function api.send(_, addr, data)
        local queue = assert(registry[addr], "No route")
        queue[#queue + 1] = { addr = endpoint, data = data }
    end
    function api.poll(_, limit)
        api.limit = limit
        local result = {}
        for i = 1, math.min(limit, #inbox) do result[i] = table.remove(inbox, 1) end
        return result
    end
    function api.close()
        registry[endpoint] = nil
        endpoint = nil
    end
    return api
end

local received
local host_net = native("127.0.0.1:30001")
local host = assert(Lan.open({
    mode = "host", now = clock, net = host_net, max_seats = 12,
    on_intent = function(seat, intent) received = { seat, intent } end,
    on_chat_page = function(seat, channel, offset) return { epoch = "0", offset = offset, total = 1, rows = { { name = "P" .. seat, text = channel } } } end,
}))
assert(host.address == "127.0.0.1:28842", "default address")
assert(not Lan.open({ mode = "host", now = clock, address = "0.0.0.0:28842", net = native("x") }))
assert(not Lan.open({ mode = "join", now = clock, address = "123.1.1.2:28842", net = native("y") }))
local client = assert(Lan.open({
    mode = "join", now = clock, address = " 127.000.0.1:28842 ", net = native("127.0.0.1:30002"), max_seats = 12,
}))
assert(client.update())
assert(host.update())
assert(host_net.limit == 128, "large rooms read more packets per frame")
assert(client.update())
assert(select(2, client.view()) == 2)
assert(host.publish({ phase = "night", players = { { role = "Mafia" }, { role = "Doctor" } },
    chat_channels = { [2] = { here = { epoch = "0" } } } }))
assert(client.update())
local view = client.view()
assert(view.role == "Doctor" and not view.players[1].role)
assert(client.intent({ action = "vote", target = 1 }))
assert(not client.intent({ action = "fly" }) and not client.intent({ action = "vote", target = 13 }))
assert(host.update())
assert(received[1] == 2 and received[2].target == 1)
assert(client.request_chat("here", 0) and host.update() and client.update())
assert(client.chat_page().rows[1].text == "here" and client.chat_page().rows[1].name == "P2")
assert(not host.intent({ action = "vote", target = 1 }) and host.chat_page() == nil)

-- A guest on another map is told which map the host runs.
local wrong = assert(Lan.open({ mode = "join", now = clock, map_id = "signal_yard", net = native("127.0.0.1:30003") }))
assert(wrong.update() and host.update() and wrong.update())
assert(wrong.map_problem() == "watch_room" and select(2, wrong.view()) == nil)

assert(host.close() and host.close())
assert(not host.update())
assert(client.close())
assert(not client.intent({ action = "vote", target = 1 }))
print("LAN link: addresses, engine Net contract, join, snapshot, intent, chat pages, wrong map and close passed")
