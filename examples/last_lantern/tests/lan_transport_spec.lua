local Protocol = dofile("assets/scripts/lan_session.lua")
local Transport = dofile("assets/scripts/lan_transport.lua")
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
        assert(limit == 64)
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
local host = assert(Transport.open({
    protocol = Protocol, mode = "host", now = clock, net = native("127.0.0.1:30001"),
    on_intent = function(seat, intent) received = { seat, intent } end,
}))
assert(host.address == "127.0.0.1:28842")
assert(not Transport.open({ protocol = Protocol, mode = "host", now = clock, address = "0.0.0.0:28842" }))
assert(not Transport.open({ protocol = Protocol, mode = "join", now = clock, address = "123.1.1.2:28842" }))
local client = assert(Transport.open({
    protocol = Protocol, mode = "join", now = clock, address = " 127.000.0.1:28842 ",
    net = native("127.0.0.1:30002"),
}))
assert(client.update())
assert(host.update())
assert(client.update())
assert(select(2, client.view()) == 2)
assert(host.publish({ phase = "night", players = { { role = "Mafia" }, { role = "Doctor" } } }))
assert(client.update())
local view = client.view()
assert(view.role == "Doctor" and not view.players[1].role)
assert(client.intent({ action = "vote", target = 1 }))
assert(host.update())
assert(received[1] == 2 and received[2].target == 1)
assert(host.close() and host.close())
assert(not host.update())
assert(not client.intent({ action = "vote", target = 1 }))
assert(client.close())
print("LAN transport: normalization, native API contract, join, snapshot, intent and close passed")
