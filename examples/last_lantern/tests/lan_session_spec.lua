dofile("tests/modules.lua")
local Lan = dofile("assets/scripts/lan_session.lua")
local now = 0
local host, clients = nil, {}
local joined, departed, delivered = {}, {}, {}
local host_packets, client_packets = {}, {}
local function clock() return now end
local function flush()
    while #host_packets + #client_packets > 0 do
        while #client_packets > 0 do
            local item = table.remove(client_packets, 1)
            host.receive(item.addr, item.packet)
        end
        while #host_packets > 0 do
            local item = table.remove(host_packets, 1)
            if clients[item.addr] then clients[item.addr].receive("host", item.packet) end
        end
    end
end

host = Lan.host({
    now = clock, max_seats = 3,
    send = function(addr, packet) host_packets[#host_packets + 1] = { addr = addr, packet = packet } end,
    on_join = function(seat) joined[#joined + 1] = seat end,
    on_leave = function(seat) departed[#departed + 1] = seat end,
    on_intent = function(seat, intent) delivered[#delivered + 1] = { seat = seat, data = intent } end,
})

local function client(addr, attempt)
    clients[addr] = Lan.join({
        host = "host", now = clock, max_seats = 3, attempt = attempt,
        send = function(_, packet) client_packets[#client_packets + 1] = { addr = addr, packet = packet } end,
    })
    clients[addr].poll()
    return clients[addr]
end

local first, second = client("peer1", 101), client("peer2", 102)
flush()
assert(first.seat == 2 and second.seat == 3 and #joined == 2)
local function join(attempt, version)
    return { p = Lan.PROTOCOL, v = version or Lan.VERSION, kind = "join", attempt = attempt, compat = { map = "watch_room" } }
end
assert(not host.receive("peer3", join(102))) -- Room full (3 seats).
assert(not host.receive("peer3", join(103, -1)))

local wrong = Lan.join({
    host="host",now=clock,attempt=707,map_id="signal_yard",
    send=function(_,p) client_packets[#client_packets+1]={addr="wrong",packet=p} end,
})
clients.wrong=wrong
wrong.poll()
flush()
assert(wrong.problem=="watch_room" and not wrong.seat and not host.seat_of("wrong"))

do
    local newcomer=Lan.join({host="host",now=clock,attempt=812,map_id="watch_room",send=function() end})
    local function reject(id)
        return newcomer.receive("host",{p=Lan.PROTOCOL,v=Lan.VERSION,kind="reject",attempt=812,reason="mismatch",key="map",expected=id})
    end
    assert(reject("../bad") and newcomer.problem==nil)
    assert(reject("future_downloaded_map") and newcomer.problem=="future_downloaded_map")
end

local state = {
    phase = "night", day = 2, remaining = 13, summary = "Public",
    players = {
        { role = "Mafia", name = "A", alive = true, secret = "hidden" },
        { role = "Detective", name = "B", alive = true, x = 3 },
        { role = "Doctor", name = "C", alive = true, z = 4 },
    },
    private_clues = { [2] = "A is Mafia", [3] = "Protection is active" },
}
host.publish(state)
local snapshot = host_packets[1].packet
local viewer
for _, item in ipairs(host_packets) do
    if item.addr == "peer1" then snapshot = item.packet; viewer = item.addr end
end
assert(viewer)
flush()
assert(first.view.role == "Detective" and first.view.clue == "A is Mafia")
assert(second.view.role == "Doctor" and second.view.clue == "Protection is active")
assert(first.view.players[1].role == nil and first.view.players[2].role == nil)
assert(first.view.players[1].secret == nil and first.view.private_clues == nil)
assert(not first.receive("host", snapshot)) -- Stale snapshot.
assert(not first.receive("not-host", { p = Lan.PROTOCOL, kind = "state", v = Lan.VERSION }))

assert(first.intent({ action = "vote", target = 1, seat = 3 }))
local vote = client_packets[1].packet
vote.data.actor_id = 3 -- Raw extraneous fields never become actor identity or callback data.
assert(not host.receive("peer3", vote)) -- Unknown endpoint.
assert(not host.receive("peer2", vote)) -- Wrong session generation.
assert(not host.receive("peer1", { p = Lan.PROTOCOL, kind = "message", v = 0, seq = 2, generation = vote.generation, data = { action = "ready" } }))
assert(not host.receive("peer1", {
    p = Lan.PROTOCOL, kind = "message", v = Lan.VERSION, seq = 20, generation = vote.generation,
    data = { action = "move", forward = 0/0, strafe = 0, yaw = 0 },
}))
assert(not host.receive("peer1", {
    p = Lan.PROTOCOL, kind = "message", v = Lan.VERSION, seq = 21, generation = vote.generation,
    data = { action = "teleport" },
}))
flush()
assert(#delivered == 1 and delivered[1].seat == 2 and delivered[1].data.target == 1)
assert(delivered[1].data.actor_id == nil)
assert(not host.receive("peer1", vote)) -- Duplicate.
assert(not first.intent({ action = "strike", target = 4 }))

now = 4
first.poll()
flush()
now = 6
host.poll()
assert(host.seat_of("peer1") == 2 and host.seat_of("peer2") == nil and departed[1] == 3)
state.phase = "ended"
host.publish(state)
flush()
assert(first.view.players[1].role == "Mafia")
assert(host.receive("peer2", join(103)))
assert(host.seat_of("peer2") == 3)
assert(not host.receive("peer2", vote))

state.phase, state.emp_remaining, state.emp_used = "night", 7, true
state.players[1].x, state.players[1].z, state.players[1].yaw = 6, 7, 8
state.players[2].connected, state.players[3].connected = true, false
local blinded = Lan.project(state, 2)
assert(blinded.players[1].x == nil and blinded.players[1].z == nil and blinded.players[1].yaw == nil)
assert(blinded.players[2].x == 3 and blinded.players[3].z == nil and blinded.emp_used == nil)
assert(blinded.players[1].connected == nil and blinded.players[2].connected == true
    and blinded.players[3].connected == false)
local mafia_view = Lan.project(state, 1)
assert(mafia_view.players[3].z == 4 and mafia_view.emp_used == true)
state.players[1].alive = false
local dead_mafia = Lan.project(state, 1)
assert(dead_mafia.players[2].x == nil and dead_mafia.players[1].x == 6 and dead_mafia.emp_used == nil)
state.emp_remaining = 0
assert(Lan.project(state, 2).players[1].x == 6)

print("LAN protocol handshake, isolation, validation, replay, heartbeat and reveal passed")
