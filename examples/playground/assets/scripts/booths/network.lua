local Link = Modules.require("vetrace/net/link.lua")

local function open(booth, mode, address)
    local link, problem = Link.open({
        mode = mode, channel = "playground-" .. mode, address = address, protocol = "vetrace-playground", version = 1,
        now = function() return booth.time end, max_seats = 2,
        validate_message = function(data) return type(data.count) == "number" and { count = data.count } or nil end,
        on_message = function(_, data) booth.heard = data and data.count or booth.heard end,
    })
    if not link then booth.problem = problem end
    return link
end

return {
    ready = function(booth)
        booth.wait, booth.sent = 0, 0
        booth.host = open(booth, "host", "127.0.0.1:0")
        if booth.host then booth.client = open(booth, "join", Net.local_addr("playground-host")) end
    end,

    update = function(booth, dt)
        local at = booth.at("Host ball")
        at.x, at.z = -2.7 + math.sin(booth.time * 1.3) * 1.5, -1.6 + math.sin(booth.time * 2.6) * 1.2
        if not booth.client then booth.say("Network text", "No network: " .. tostring(booth.problem)); return end
        booth.host.update()
        booth.client.update()
        booth.wait = booth.wait - dt
        if booth.wait <= 0 then
            booth.wait = 1 / 30
            booth.host.publish({ x = at.x + 2.7, z = at.z })
        end
        local view = booth.client.view()
        if view then
            local copy = booth.at("Client ball")
            copy.x, copy.z = 2.7 + view.x, view.z
            if booth.sent == 0 then
                booth.sent = 1
                booth.client.send({ count = 42 }, { reliable = true })
            end
        end
        booth.say("Network text", view and "Connected as player " .. tostring(booth.client.seat()) or "Connecting")
        booth.find("Wire"):set_scale(6 + math.sin(booth.time * 20), 1, 1)
    end,

    checks = {
        ["the client joins the host"] = function(booth) return booth.client ~= nil and booth.client.view() ~= nil, booth.problem end,
        ["the client's ball follows"] = function(booth)
            local host, client = booth.at("Host ball"), booth.at("Client ball")
            return booth.time > 2 and math.abs(host.x + 5.4 - client.x) < 0.4 and math.abs(host.z - client.z) < 0.4 and math.abs(client.x - 2.7) > 0.3
        end,
        ["the host gets a message"] = function(booth) return booth.heard == 42 end,
    },
}
