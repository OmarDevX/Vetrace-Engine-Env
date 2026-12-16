-- Vetrace standard library: a lobby session over the engine's UDP `Net` API.
--
--   local Link = Modules.require("vetrace/net/link.lua")
--   local link, err = Link.open({
--       mode = "host",                 -- or "join"
--       channel = "my-game",           -- Net channel name
--       address = "192.168.1.25:28842",
--       protocol = "my-game", version = 3, now = function() return clock end,
--       max_seats = 8, compat = { map = "yard" },
--       project = function(state, seat) ... end,          -- host
--       validate_message = function(data, seat) ... end,  -- host
--       on_message = function(seat, data) ... end,        -- host
--   })
--   -- every frame:   link.update()
--   -- host:          link.publish(state); link.event(data)
--   --                link.message(seat, data, {reliable=}); link.broadcast(data, {reliable=})
--   -- client:        link.send(data, {reliable=}); link.request(data); link.view(); link.seat()
--   --                link.leave()
--   link.close()
--
-- Any option `vetrace/net/session.lua` accepts can be passed through.
local Session = Modules.require("vetrace/net/session.lua")

local Link = { POLL_LIMIT = 64 }

-- Parse "a.b.c.d:port". Returns the canonical address, or nil and a reason.
-- options.private_only (default true) allows only loopback and private LAN
-- ranges; options.allow_zero_port lets a host ask the OS for a free port.
-- Third return value: true for a loopback address.
function Link.parse_address(raw, options)
    options = options or {}
    if type(raw) ~= "string" then return nil, "Enter an IPv4 address and port." end
    local a, b, c, d, port = raw:match("^%s*(%d%d?%d?)%.(%d%d?%d?)%.(%d%d?%d?)%.(%d%d?%d?):(%d%d?%d?%d?%d?)%s*$")
    if not a then return nil, "Enter an IPv4 address and port." end
    a, b, c, d, port = tonumber(a), tonumber(b), tonumber(c), tonumber(d), tonumber(port)
    if a > 255 or b > 255 or c > 255 or d > 255 or port > 65535 or (port == 0 and not options.allow_zero_port) then
        return nil, "IPv4 address or port is out of range."
    end
    local loopback = a == 127
    local private = loopback or a == 10 or (a == 172 and b >= 16 and b <= 31) or (a == 192 and b == 168)
    if options.private_only ~= false and not private then return nil, "Use a loopback or private LAN address." end
    return string.format("%d.%d.%d.%d:%d", a, b, c, d, port), nil, loopback
end

function Link.open(opts)
    if opts.mode ~= "host" and opts.mode ~= "join" then return nil, "Select host or join." end
    if type(opts.channel) ~= "string" then return nil, "Link channel is not configured." end
    if type(opts.now) ~= "function" then return nil, "Link clock is not configured." end
    local is_host = opts.mode == "host"
    local address, problem, loopback = Link.parse_address(opts.address or opts.default_address,
        { allow_zero_port = is_host, private_only = opts.private_only })
    if not address then return nil, problem end
    local net = opts.net or Net
    if type(net) ~= "table" then return nil, "Vetrace UDP is unavailable." end
    -- A joiner binds an ephemeral reply socket. On a LAN the OS must pick the
    -- interface; replies are still accepted only from the exact host address.
    local bind = is_host and address or (loopback and "127.0.0.1:0" or "0.0.0.0:0")
    local channel = opts.channel
    local opened = false
    local ok, local_address = pcall(function()
        if net.is_open(channel) then error("A link on channel '" .. channel .. "' is already open.") end
        net.open(channel, bind)
        opened = true
        return net.local_addr(channel)
    end)
    if not ok then
        if opened then pcall(net.close, channel) end
        return nil, tostring(local_address)
    end

    local closed, last_error = false, nil
    local cfg = {}
    for key, value in pairs(opts) do cfg[key] = value end
    cfg.send = function(addr, packet)
        local sent, err = pcall(net.send, channel, addr, packet)
        if not sent then last_error = tostring(err) end
    end
    cfg.host = address
    local session = is_host and Session.host(cfg) or Session.join(cfg)
    local poll_limit = opts.poll_limit or Link.POLL_LIMIT
    local link = { mode = opts.mode, address = is_host and local_address or address,
        local_address = local_address, session = session }

    local function attempt(fn)
        if closed then return false, "Link is closed." end
        last_error = nil
        local result = fn()
        return result ~= false and last_error == nil, last_error
    end

    -- Read the socket and run the session. Returns ok, error.
    function link.update()
        return attempt(function()
            local read, inbox = pcall(net.poll, channel, poll_limit)
            if read then
                for _, item in ipairs(inbox) do
                    if type(item.addr) == "string" and type(item.data) == "table" then
                        session.receive(item.addr, item.data)
                    end
                end
            else
                last_error = tostring(inbox)
            end
            session.poll()
        end)
    end

    function link.publish(state)
        if not is_host then return false, "Only the host publishes." end
        return attempt(function() session.publish(state) end)
    end

    -- Client -> host message. Use link.message/link.broadcast on the host.
    function link.send(data, options)
        if is_host then return false, "The host sends with link.message or link.broadcast." end
        return attempt(function() return session.send(data, options) end)
    end

    -- Host -> one seat.
    function link.message(seat, data, options)
        if not is_host then return false, "Only the host messages seats." end
        return attempt(function() return session.send(seat, data, options) end)
    end

    -- Host -> every seat.
    function link.broadcast(data, options)
        if not is_host then return false, "Only the host broadcasts." end
        return attempt(function() return session.broadcast(data, options) > 0 end)
    end

    -- Host: queue an event for the next publish.
    function link.event(data)
        if not is_host then return false, "Only the host queues events." end
        return attempt(function() return session.event(data) end)
    end

    -- Client: tell the host we are leaving. The link stays open until close.
    function link.leave()
        if is_host then return false, "The host closes the link instead." end
        return attempt(function() return session.leave() end)
    end

    function link.request(data)
        if is_host then return nil end
        local id
        local ok_request = attempt(function() id = session.request(data); return id ~= nil end)
        return ok_request and id or nil
    end

    function link.view()
        return not closed and not is_host and session.view or nil
    end

    function link.seat()
        if closed then return nil end
        return is_host and 1 or session.seat
    end

    function link.problem()
        return not closed and not is_host and session.problem or nil
    end

    function link.is_open()
        return not closed
    end

    function link.close()
        if closed then return true end
        local done, err = pcall(net.close, channel)
        if done then closed = true end
        return done, not done and tostring(err) or nil
    end

    return link
end

return Link
